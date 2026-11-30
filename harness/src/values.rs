use std::cell::RefCell;

use soroban_sdk::{
    testutils::Address as _,
    xdr::{ScSpecEntry, ScSpecFunctionV0, ScSpecTypeDef, ScSpecUdtUnionCaseV0, ScVal},
    Address, Bytes, Env, IntoVal, Map, String as SorobanString, Symbol, TryFromVal, Val,
    Vec as SorobanVec, I256, U256,
};

const MAX_DEPTH: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Valid,
    Zero,
    Negative,
}

pub struct Argument {
    pub name: String,
    pub value: Val,
    pub shown: String,
}

pub struct Generator<'a> {
    env: &'a Env,
    entries: &'a [ScSpecEntry],
    addresses: RefCell<Vec<String>>,
}

impl<'a> Generator<'a> {
    pub fn new(env: &'a Env, entries: &'a [ScSpecEntry]) -> Self {
        Self {
            env,
            entries,
            addresses: RefCell::new(Vec::new()),
        }
    }

    pub fn addresses(&self) -> Vec<String> {
        self.addresses.borrow().clone()
    }

    pub fn arguments(
        &self,
        function: &ScSpecFunctionV0,
        changed: Option<(usize, Shape)>,
    ) -> Option<Vec<Argument>> {
        function
            .inputs
            .iter()
            .enumerate()
            .map(|(index, input)| {
                let shape = match changed {
                    Some((target, shape)) if target == index => shape,
                    _ => Shape::Valid,
                };
                let value = self.value(&input.type_, shape, 0)?;
                Some(Argument {
                    name: input.name.to_utf8_string_lossy(),
                    shown: describe(&input.type_, shape),
                    value,
                })
            })
            .collect()
    }

    fn value(&self, ty: &ScSpecTypeDef, shape: Shape, depth: usize) -> Option<Val> {
        if depth > MAX_DEPTH {
            return None;
        }
        let env = self.env;
        let number: i64 = match shape {
            Shape::Valid => 1,
            Shape::Zero => 0,
            Shape::Negative => -1,
        };
        Some(match ty {
            ScSpecTypeDef::Bool => true.into_val(env),
            ScSpecTypeDef::Void => Val::VOID.into(),
            ScSpecTypeDef::U32 => (number.max(0) as u32).into_val(env),
            ScSpecTypeDef::I32 => (number as i32).into_val(env),
            ScSpecTypeDef::U64 => (number.max(0) as u64).into_val(env),
            ScSpecTypeDef::I64 => (number as i64).into_val(env),
            ScSpecTypeDef::U128 => (number.max(0) as u128).into_val(env),
            ScSpecTypeDef::I128 => (number as i128).into_val(env),
            ScSpecTypeDef::U256 => U256::from_u32(env, number.max(0) as u32).into_val(env),
            ScSpecTypeDef::I256 => I256::from_i32(env, number as i32).into_val(env),
            ScSpecTypeDef::Bytes => {
                Bytes::from_slice(env, if shape == Shape::Zero { &[] } else { &[1] }).into_val(env)
            }
            ScSpecTypeDef::BytesN(n) => {
                Bytes::from_slice(env, &vec![0; n.n as usize]).into_val(env)
            }
            ScSpecTypeDef::String => {
                SorobanString::from_str(env, if shape == Shape::Zero { "" } else { "a" })
                    .into_val(env)
            }
            ScSpecTypeDef::Symbol => Symbol::new(env, "a").into_val(env),
            ScSpecTypeDef::Address | ScSpecTypeDef::MuxedAddress => {
                let value: Val = Address::generate(env).into_val(env);
                if let Ok(address) = ScVal::try_from_val(env, &value) {
                    self.addresses.borrow_mut().push(format!("{address:?}"));
                }
                value
            }
            ScSpecTypeDef::Option(inner) => self.value(&inner.value_type, shape, depth + 1)?,
            ScSpecTypeDef::Vec(inner) => {
                let mut items = SorobanVec::<Val>::new(env);
                if shape != Shape::Zero {
                    items.push_back(self.value(&inner.element_type, Shape::Valid, depth + 1)?);
                }
                items.into_val(env)
            }
            ScSpecTypeDef::Map(_) => Map::<Val, Val>::new(env).into_val(env),
            ScSpecTypeDef::Tuple(inner) => {
                let mut items = SorobanVec::<Val>::new(env);
                for part in inner.value_types.iter() {
                    items.push_back(self.value(part, shape, depth + 1)?);
                }
                items.into_val(env)
            }
            ScSpecTypeDef::Udt(udt) => self.user_type(&udt.name.to_utf8_string_lossy(), depth)?,
            _ => return None,
        })
    }

    fn user_type(&self, name: &str, depth: usize) -> Option<Val> {
        let env = self.env;
        self.entries.iter().find_map(|entry| match entry {
            ScSpecEntry::UdtStructV0(item) if item.name.to_utf8_string_lossy() == name => {
                let mut fields: Vec<(String, &ScSpecTypeDef)> = item
                    .fields
                    .iter()
                    .map(|f| (f.name.to_utf8_string_lossy(), &f.type_))
                    .collect();
                let tuple_like = fields
                    .iter()
                    .all(|(field, _)| field.chars().all(|c| c.is_ascii_digit()));
                if tuple_like {
                    let mut items = SorobanVec::<Val>::new(env);
                    for (_, ty) in &fields {
                        items.push_back(self.value(ty, Shape::Valid, depth + 1)?);
                    }
                    return Some(items.into_val(env));
                }
                fields.sort_by(|a, b| a.0.cmp(&b.0));
                let mut map = Map::<Symbol, Val>::new(env);
                for (field, ty) in &fields {
                    map.set(
                        Symbol::new(env, field),
                        self.value(ty, Shape::Valid, depth + 1)?,
                    );
                }
                Some(map.into_val(env))
            }
            ScSpecEntry::UdtEnumV0(item) if item.name.to_utf8_string_lossy() == name => {
                item.cases.first().map(|case| case.value.into_val(env))
            }
            ScSpecEntry::UdtUnionV0(item) if item.name.to_utf8_string_lossy() == name => {
                let case = item.cases.first()?;
                let mut items = SorobanVec::<Val>::new(env);
                match case {
                    ScSpecUdtUnionCaseV0::VoidV0(c) => items
                        .push_back(Symbol::new(env, &c.name.to_utf8_string_lossy()).into_val(env)),
                    ScSpecUdtUnionCaseV0::TupleV0(c) => {
                        items.push_back(
                            Symbol::new(env, &c.name.to_utf8_string_lossy()).into_val(env),
                        );
                        for part in c.type_.iter() {
                            items.push_back(self.value(part, Shape::Valid, depth + 1)?);
                        }
                    }
                }
                Some(items.into_val(env))
            }
            ScSpecEntry::UdtErrorEnumV0(item) if item.name.to_utf8_string_lossy() == name => {
                item.cases.first().map(|case| case.value.into_val(env))
            }
            _ => None,
        })
    }
}

fn describe(ty: &ScSpecTypeDef, shape: Shape) -> String {
    let word = match shape {
        Shape::Valid => "a plain value",
        Shape::Zero => "zero or empty",
        Shape::Negative => "-1",
    };
    format!("{word} for {}", short_type(ty))
}

pub fn short_type(ty: &ScSpecTypeDef) -> String {
    match ty {
        ScSpecTypeDef::Udt(udt) => udt.name.to_utf8_string_lossy(),
        other => format!("{other:?}")
            .split(['(', ' '])
            .next()
            .unwrap_or("")
            .to_lowercase(),
    }
}

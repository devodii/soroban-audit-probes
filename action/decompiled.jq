(if $inspect != "" and ((.decompiled // []) | length > 0) then "Inspect this in the browser, powered by Inferara: \($inspect)" else empty end),
((.decompiled // [])[]
| "::group::Decompiled \(.function), reconstructed by Inferara soroban-ret (bodies are inferred, not your source)",
  .source,
  "::endgroup::")

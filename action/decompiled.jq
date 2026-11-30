(if $inspect != "" and ((.decompiled // []) | length > 0) then "Open it in Inferara Dev Tools: \($inspect)" else empty end),
((.decompiled // [])[]
| "::group::Decompiled \(.function), reconstructed by Inferara soroban-ret (bodies are inferred, not your source)",
  .source,
  "::endgroup::")

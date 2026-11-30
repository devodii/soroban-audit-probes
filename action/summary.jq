def shown: .args | to_entries | map("\(.key): \(.value)") | join(", ");

"### `\($file)`",
"",
(if .contract.loaded then
  "The probes could run \([.functions[] | select(.exercised)] | length) of \(.functions | length) functions."
  + (if .contract.calls_auth_function then "" else " This contract never calls an authorisation function, so it cannot tell callers apart." end)
else "The contract could not be loaded in the test environment: \(.contract.load_error)" end),
"",
"| Probe | Result | How sure | Detail |",
"|---|---|---|---|",
(.probes[] | select(.outcome != "not-applicable") | "| \(.probe) | \(.outcome) | \(.confidence // "") | \(.reason) |"),
"",
(.probes[] | select(.outcome == "flagged") |
  "<details><summary>\(.probe), the calls that show it</summary>\n\n"
  + ([.calls[] | "- **\(.step)**, `\(.function)(\(shown))` returned \(.result)" + (if .changed_state then " and changed state" else "" end)] | join("\n"))
  + "\n\n</details>\n"),
(if (.decompiled // []) | length > 0 then
  "<details><summary>Inspect the flagged code, decompiled by Inferara soroban-ret</summary>\n\nThis is a reconstruction from the compiled WASM, not your source. Signatures are exact, bodies are inferred.\n\n"
  + (if $inspect != "" then "[Open it in the inspector, powered by Inferara](\($inspect))\n\n" else "" end)
  + ([.decompiled[] | "```rust\n\(.source)\n```"] | join("\n\n"))
  + "\n\n</details>\n"
else empty end)

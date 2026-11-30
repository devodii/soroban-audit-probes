def shown: .args | to_entries | map("\(.key): \(.value)") | join(", ");

.probes[]
| select(.outcome == "flagged")
| "::group::Trace, \(.probe) in \(.function)",
  "What the probe did, step by step:",
  (.calls[] | "  \(.step): \(.function)(\(shown)) returned \(.result)" + (if .changed_state then ", state changed" else "" end)),
  "Why it is flagged: \(.reason)",
  "How sure: \(.confidence // "candidate")",
  "::endgroup::"

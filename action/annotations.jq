.probes[]
| select(.outcome == "flagged")
| "::\(if .confidence == "certain" then "error" else "warning" end) title=Soroban audit probe, \(.probe)::\(.function): \(.reason)"

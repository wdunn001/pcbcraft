---
type: fix
area: site
issues: [3252]
user_visible: false
docs: [site/scripts/check-links.mjs]
summary: The site link gate skips literal href and src text inside inline code and script bodies while still checking real elements inside code.
---
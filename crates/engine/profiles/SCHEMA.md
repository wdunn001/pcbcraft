# Interface rule profile schema (excerpt, schema = 1)

Optional `[record]` fields `version` and `date` label the file for library listings. When
`[record]` is present, `source` must be 1 to 512 bytes. Omitted `kind` loads as
`interface_profile`.

Known `value_source.field` keys:

- `net_class.clearance`
- `net_class.width`
- `net_class.min_width`
- `net_class.max_width`
- `net_class.target_length`
- `net_class.length_tolerance`
- `net_class.rise_time`
- `pair.gap`
- `pair.length_tolerance`
- `pair_rule.clearance`
- `rule_area.clearance`
- `rule_area.forbid`
- `rule_area.footprint_ref`
- `keepout.*` / `placement.*` rows (mapped to rule areas with forbid kinds)

Phase 2 fields (reported as unsupported until mapped):

- `length_group`
- `net_class.max_length`
- `net_class.limits.max_routed_length`
- `net_class.limits.max_stub`
- `net_class.limits.max_vias`
- `pair.equal_vias`

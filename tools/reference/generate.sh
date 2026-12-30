#!/usr/bin/env bash
# Regenerate crates/sim/tests/fixtures/independent/*/golden.txt using a local
# reference circuit simulator (release 47). Never run from CI or from the app.
set -euo pipefail

# Pass the checkout path when this runs from a copy outside the repository.
root="$(cd "${1:-$(dirname "$0")/../..}" && pwd)"
fixtures="$root/crates/sim/tests/fixtures/independent"
models="$root/crates/sim/tests/fixtures/models"

if ! command -v ngspice >/dev/null 2>&1; then
  echo "ngspice is required on the host" >&2
  exit 1
fi

exec python3 - "$fixtures" "$models" <<'PY'
import hashlib
import re
import subprocess
import sys
from pathlib import Path

fixtures = Path(sys.argv[1])
models = Path(sys.argv[2])
TITLE = "* reference golden deck\n"
TIGHT = ".options reltol=1e-6 vntol=1e-9 abstol=1e-15 chgtol=1e-17"
DEFAULT = ".options reltol=0.001 vntol=1e-6 abstol=1e-12 chgtol=1e-14"
NAME = "reference circuit simulator"

# Each case: operating point nodes, transient probe, and optional line rewrites
# so DC decks get a step for the transient run.
CASES = {
    "diode": {
        "op": ["a"],
        "tran": ("va", "a", "1m", "10u", "5m", 5.0, "nonlinear"),
        "pulse": [(re.compile(r"^V1\s+in\s+0\s+5\s*$", re.I), "V1 in 0 PULSE(0 5 0 1n 1n 1 2)")],
    },
    "bjt": {
        "op": ["b", "c"],
        "tran": ("vc", "c", "4m", "2u", "4m", 10.0, "nonlinear"),
        "pulse": [(re.compile(r"^V1\s+vcc\s+0\s+10\s*$", re.I), "V1 vcc 0 PULSE(0 10 0 1n 1n 1 2)")],
    },
    "mos3": {
        "op": ["d", "doff"],
        "tran": ("vd", "d", "1m", "10u", "2m", 5.0, "nonlinear"),
        "pulse": [(re.compile(r"^V1\s+vcc\s+0\s+5\s*$", re.I), "V1 vcc 0 PULSE(0 5 0 1n 1n 1 2)")],
    },
    "mos8": {
        "op": ["d", "off"],
        "tran": ("vd", "d", "1m", "10u", "2m", 1.8, "nonlinear"),
        "pulse": [(re.compile(r"^V1\s+vcc\s+0\s+1\.8\s*$", re.I), "V1 vcc 0 PULSE(0 1.8 0 1n 1n 1 2)")],
    },
    "mos14": {
        "op": ["d", "off"],
        "tran": ("vd", "d", "1m", "10u", "2m", 1.8, "nonlinear"),
        "pulse": [(re.compile(r"^V1\s+vcc\s+0\s+1\.8\s*$", re.I), "V1 vcc 0 PULSE(0 1.8 0 1n 1n 1 2)")],
    },
    "opamp": {
        "op": ["out"],
        "tran": ("vout", "out", "1m", "10u", "2m", 1.1, "linear"),
        "pulse": [(re.compile(r"^VIN\s+in\s+0\s+0\.1\s*$", re.I), "VIN in 0 PULSE(0 0.1 0 1n 1n 1 2)")],
    },
    "regulator": {
        "op": ["out", "sag"],
        "tran": ("vout", "out", "5m", "10u", "10m", 9.0, "nonlinear"),
        "pulse": [(re.compile(r"^V1\s+in\s+0\s+9\s*$", re.I), "V1 in 0 PULSE(0 9 0 1n 1n 1 2)")],
    },
    "rc": {
        "op": ["2"],
        "tran": ("v2", "2", "1m", "10u", "5m", 5.0, "linear"),
        "pulse": [],
    },
    "rlc": {
        "op": ["3"],
        "tran": ("v3", "3", "1m", "1u", "2.1m", 1.0, "linear"),
        "pulse": [],
    },
    "lc": {
        "op": ["2"],
        "tran": ("v2", "2", "1m", "1u", "2m", 1.0, "linear"),
        "pulse": [],
    },
    "rectifier": {
        "op": ["out"],
        "tran": ("vout", "out", "4.5m", "2u", "5m", 5.0, "nonlinear"),
        "pulse": [],
    },
    "common_emitter": {
        "op": ["c"],
        "tran": ("vc", "c", "4m", "2u", "4m", 1.0, "nonlinear"),
        "pulse": [],
    },
}


def raw_body(case: str) -> list[str]:
    text = (fixtures / case / "deck.cir").read_text()
    lines = []
    for ln in text.splitlines():
        if ln.strip().lower().startswith(".end"):
            continue
        match = re.match(r"\s*\.include\s+(\S+)", ln, re.I)
        if match:
            name = match.group(1).strip('"')
            lines.append(f".include {models / name}")
        else:
            lines.append(ln)
    return lines


def body(case: str, pulse: list) -> str:
    out = []
    matched = [False] * len(pulse)
    for ln in raw_body(case):
        replaced = ln
        stripped = ln.strip()
        for i, (pat, sub) in enumerate(pulse):
            if pat.match(stripped):
                replaced = sub
                matched[i] = True
                break
        out.append(replaced)
    for i, (pat, _sub) in enumerate(pulse):
        if not matched[i]:
            raise RuntimeError(f"{case}: pulse rule did not match any deck line: {pat.pattern}")
    return "\n".join(out) + "\n"


def run(case: str, deck: str) -> str:
    path = Path(f"/tmp/golden_{case}.cir")
    path.write_text(deck)
    proc = subprocess.run(
        ["ngspice", "-b", str(path)],
        cwd=fixtures / case,
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"{case}: ngspice failed:\n{proc.stderr[-800:]}")
    return proc.stdout


def parse_op(out: str, ncol: int):
    tables = list(re.finditer(r"Index\s+([^\n]+)\n-+\n((?:\d+\t[^\n]+\n)+)", out))
    row = tables[-1].group(2).strip().split("\n")[0].split("\t")[1 : 1 + ncol]
    return [float(x) for x in row]


def parse_measure(out: str, name: str) -> float:
    m = re.search(rf"^{re.escape(name)}\s+=\s+([\d.eE+\-]+)", out, re.M)
    if not m:
        raise RuntimeError(out[-500:])
    return float(m.group(1))


def mkdeck(opts: str, core: str, tail: str) -> str:
    return TITLE + opts + "\n" + core + tail


def write(case: str, lines: list[str]) -> None:
    body_text = "\n".join(lines) + "\n"
    num_hash = hashlib.sha256(body_text.encode()).hexdigest()
    deck_hash = hashlib.sha256((fixtures / case / "deck.cir").read_bytes()).hexdigest()
    header = [
        f"simulator_name={NAME}",
        "simulator_release=47",
        "command=reference simulator batch deck with tight and default option blocks",
        f"deck_sha256={deck_hash}",
        f"numbers_sha256={num_hash}",
    ]
    (fixtures / case / "golden.txt").write_text("\n".join(header + lines) + "\n")


for case, spec in CASES.items():
    op_nodes = spec["op"]
    pulse = spec["pulse"]

    def op_vals(opts: str):
        prints = " ".join(f"v({n})" for n in op_nodes)
        deck = mkdeck(opts, body(case, []), f".op\n.print op {prints}\n.end\n")
        return dict(zip(op_nodes, parse_op(run(case, deck), len(op_nodes))))

    tight_op, loose_op = op_vals(TIGHT), op_vals(DEFAULT)

    mname, node, at, step, end, swing, curve = spec["tran"]

    def tran_val(opts: str) -> float:
        deck = mkdeck(
            opts,
            body(case, pulse),
            f".tran {step} {end}\n.measure tran {mname} FIND v({node}) AT={at}\n.end\n",
        )
        return parse_measure(run(case, deck), mname)

    tight_tran, loose_tran = tran_val(TIGHT), tran_val(DEFAULT)

    lines = ["kind=both", "tight_reltol=1e-6"]
    for n in op_nodes:
        sp = max(abs(tight_op[n] - loose_op[n]), 1e-15)
        lines += [f"node.{n}={tight_op[n]:.17g}", f"spread.{n}={sp:.17g}"]
    sp_tran = max(abs(tight_tran - loose_tran), 1e-15)
    lines += [
        f"tran.node={node}",
        f"tran.time_at={at}",
        f"tran.step={step}",
        f"tran.end={end}",
        f"tran.swing={swing:.17g}",
        f"tran.curve={curve}",
        f"value={tight_tran:.17g}",
        f"spread={sp_tran:.17g}",
    ]
    write(case, lines)
    print(case, "op", tight_op, "tran", tight_tran, "spread_tran", sp_tran)
PY
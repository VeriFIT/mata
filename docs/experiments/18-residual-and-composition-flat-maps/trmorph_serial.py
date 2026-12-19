#!/usr/bin/env python3
"""Serial five-position rotations of the large trmorph compose-sequence input; needs ``$COMPOSE_TRMORPH``."""

import json
import statistics

from compose_ab import ROOT, TRMORPH, invoke

NAMES = ["base", "candidate", "flat", "round", "control"]
OUTPUT = ROOT / "trmorph-serial.jsonl"


def main():
    if TRMORPH is None:
        raise SystemExit("set COMPOSE_TRMORPH")
    jobs = [
        {
            "path": str(TRMORPH / "composition/sequence/analyzer.mata"),
            "mode": mode,
            "family": "trmorph",
            "kind": "sequence",
        }
        for mode in ("compose", "compose_nj")
    ]
    with open(OUTPUT, "w") as sink:
        for rotation in range(len(NAMES)):
            for job_index, job in enumerate(jobs):
                shift = (rotation + job_index) % len(NAMES)
                ordered = NAMES[shift:] + NAMES[:shift]
                for name in ordered:
                    result = invoke(str(ROOT / f"ops-{name}"), job, 1, 0, 0, 600)
                    row = {
                        "rotation": rotation,
                        **job,
                        "variant": name,
                        "result": result,
                    }
                    sink.write(json.dumps(row) + "\n")
                    sink.flush()
                    print(
                        rotation,
                        job["mode"],
                        name,
                        result["status"],
                        f"{result.get('median', 0):.6f}",
                        flush=True,
                    )
                    if result["status"] != "ok":
                        raise SystemExit("trmorph timing failed; see trmorph-serial.jsonl")
    with open(OUTPUT) as source:
        rows = [json.loads(line) for line in source]
    for mode in ("compose", "compose_nj"):
        selected = [row for row in rows if row["mode"] == mode]
        semantics = {(row["result"]["size"], row["result"]["checksum"]) for row in selected}
        print(mode, "semantic variants", len(semantics))
        medians = {}
        for name in NAMES:
            times = [row["result"]["median"] for row in selected if row["variant"] == name]
            medians[name] = statistics.median(times)
            print(
                mode,
                name,
                "n",
                len(times),
                "median",
                f"{medians[name]:.6f}",
                "min",
                f"{min(times):.6f}",
                "max",
                f"{max(times):.6f}",
            )
        for name in NAMES:
            print(
                mode,
                f"{name}/base",
                f"{medians[name] / medians['base']:.6f}",
                f"{name}/control",
                f"{medians[name] / medians['control']:.6f}",
            )


if __name__ == "__main__":
    main()

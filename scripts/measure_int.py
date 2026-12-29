#!/usr/bin/env python3
"""Compare the time of the large `int`s of spython with the one of CPython.

Usage:
    nix develop -c python3 scripts/measure_int.py [--runs N] [<name> ...]

It runs target/debug/spython, since the module of a program does not depend on how the compiler was
built, and the CPython of $PYTHON. The time of a program is the least of the runs, less the least
time of the same program with one iteration, which has the start and the compilation. The programs of
one line give the same output, or the script fails.
"""

import argparse
import os
import resource
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

SPYTHON = Path(__file__).parent.parent / "target" / "debug" / "spython"

TEMPLATE = """\
def main() -> None:
    {setup}
    acc: int = 0
    for i in range({count}):
        acc = {step}
    print(acc % 1000003)


main()
"""


@dataclass(frozen=True)
class Program:
    name: str
    title: str
    setup: str
    step: str
    count: int

    def source(self, count: int) -> str:
        return TEMPLATE.format(setup=self.setup, step=self.step, count=count)


PROGRAMS = [
    Program("add", "sum, 41 to 61 bits", "a = 2**40", "acc + a + i", 6000000),
    Program(
        "mul",
        "product and rest, 62 bits",
        "a = 2**62 + 12345",
        "(a + i) * (a - i) % 1000003",
        1500000,
    ),
    Program(
        "div", "2000 by 1000 bits", "a, b = 3**1260, 5**430", "(a + i) // b", 120000
    ),
    Program("mul1k", "product, 1000 bits", "a = 3**630", "(a + i) * (a - i)", 180000),
    Program("str", "4200 decimal digits", "a = 7**5000", "acc + len(str(a + i))", 1200),
    Program(
        "pow",
        "1024 bits",
        "a, m = 3**630, 2**1024 - 105",
        "pow(a + i, m - 2, m)",
        60,
    ),
    Program(
        "mul10k", "product, 10 thousand bits", "a = 3**6300", "(a + i) * (a - i)", 6000
    ),
    Program(
        "mul100k",
        "product, 100 thousand bits",
        "a = 3**63000",
        "(a + i) * (a - i)",
        120,
    ),
]


def run(command: list[str]) -> tuple[float, str]:
    """The user time of `command`, in seconds, which other work on the machine changes less than the
    time of the clock, and its output."""
    before = resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime
    done = subprocess.run(command, check=False, capture_output=True, text=True)
    elapsed = resource.getrusage(resource.RUSAGE_CHILDREN).ru_utime - before
    if done.returncode != 0:
        sys.exit(f"{' '.join(command)} failed:\n{done.stdout}{done.stderr}")
    return elapsed, done.stdout


def measure(command: str, file: Path, one: Path, runs: int) -> tuple[float, str]:
    """The time of the iterations of `file`, in seconds, and its output. `one` is the same program
    with one iteration. The two take turns, so that a busy moment of the machine reaches both."""
    times = []
    starts = []
    output = ""
    for _ in range(runs):
        elapsed, output = run([command, str(file)])
        times.append(elapsed)
        starts.append(run([command, str(one)])[0])
    return min(times) - min(starts), output


def main() -> None:
    parser = argparse.ArgumentParser(description="Compare the time of the large ints.")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("names", nargs="*", metavar="name")
    args = parser.parse_args()
    known = [p.name for p in PROGRAMS]
    for name in args.names:
        if name not in known:
            parser.error(f"no program {name}, only {', '.join(known)}")
    python = os.environ.get("PYTHON") or sys.exit(
        "PYTHON is not set; run in nix develop"
    )
    print("| Program | Iterations | spython | CPython | Ratio |")
    print("| --- | --- | --- | --- | --- |")
    with tempfile.TemporaryDirectory() as directory:
        for p in PROGRAMS:
            if args.names and p.name not in args.names:
                continue
            file = Path(directory) / f"{p.name}.py"
            one = Path(directory) / f"{p.name}_one.py"
            file.write_text(p.source(p.count))
            one.write_text(p.source(1))
            ours, output = measure(str(SPYTHON), file, one, args.runs)
            theirs, expected = measure(python, file, one, args.runs)
            if output != expected:
                sys.exit(f"{p.name}: spython gave {output!r} and CPython {expected!r}")
            print(
                f"| {p.name}: {p.title} | {p.count} | {ours * 1000:.0f} ms |"
                f" {theirs * 1000:.0f} ms | {ours / theirs:.1f} |",
                flush=True,
            )


if __name__ == "__main__":
    main()

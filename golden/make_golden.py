"""Make the golden files from the original Python tool.

Usage: python golden/make_golden.py <folder of the original nonprofit-policy-control>
Each case folder gets commands.txt and expected/<name>.out (stdout of the original).
A register command also gets expected/<name>.csv (the file it writes).
"""
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
T = "--today 2026-06-01"

LINT_SAMPLE = "lint policies --register register.csv --grants grants.csv --profile profile.json"
LINT_EDGE = "lint policies --register register.csv --grants grants.csv --profile profile.json"
CASES = {
    "clean": [
        ("lint_json", f"{T} --format json lint policies --register register.csv --grants grants.csv"),
        ("lint_text", f"{T} lint policies --register register.csv --grants grants.csv"),
        ("coverage_json", f"{T} --format json coverage --register register.csv --grants grants.csv"),
        ("coverage_text", f"coverage --register register.csv --grants grants.csv {T}"),
        ("review_json", f"{T} --format json review-due --register register.csv"),
        ("review_text", f"{T} review-due --register register.csv"),
    ],
    "sample": [
        ("lint_json", f"{T} --format json {LINT_SAMPLE}"),
        ("lint_json_verbose", f"{T} --format json --verbose {LINT_SAMPLE}"),
        ("lint_text", f"{T} {LINT_SAMPLE}"),
        ("lint_md", f"{T} --format md {LINT_SAMPLE}"),
        ("lint_no_grants", f"{T} lint policies --register register.csv"),
        ("coverage_json", f"{T} --format json coverage --register register.csv --grants grants.csv"),
        ("coverage_text", f"{T} coverage --register register.csv --grants grants.csv --verbose"),
        ("coverage_md", f"{T} --format md coverage --register register.csv --grants grants.csv"),
        ("review_json", f"{T} --format json review-due --register register.csv"),
        ("review_text", f"{T} review-due --register register.csv"),
        ("review_md", f"{T} --format md review-due --register register.csv --window 200"),
        ("register_text", "register policies --out out/register.csv"),
        ("demo", "demo"),
    ],
    "edge": [
        ("lint_json", f"{T} --format json {LINT_EDGE}"),
        ("lint_json_verbose", f"{T} --format json --verbose {LINT_EDGE}"),
        ("lint_text", f"{T} {LINT_EDGE} --window 0"),
        ("lint_md", f"{T} --format md {LINT_EDGE}"),
        ("lint_default_profile", f"{T} lint policies --register register.csv"),
        ("lint_one_file", f"{T} lint policies/c-yesterday.md policies/c-yesterday.md --register=register.csv"),
        ("coverage_json", f"{T} --format json coverage --register register.csv --grants grants.csv"),
        ("coverage_text", f"{T} coverage --register register.csv --grants grants.csv --verbose"),
        ("coverage_md", f"{T} --format md coverage --register register.csv --grants grants.csv"),
        ("review_json", f"{T} --format json review-due --register register.csv --window 400"),
        ("review_text", f"{T} review-due --register register.csv --window 0"),
        ("review_md", f"{T} --format md review-due --register register.csv --window 400"),
        ("register_json", "--format json register policies --out out/register.csv"),
    ],
}


def run(orig, cwd, args):
    env = dict(os.environ, PYTHONPATH=orig)
    p = subprocess.run([sys.executable, "-m", "policyctl"] + args.split(), cwd=cwd, env=env,
                       capture_output=True, text=True, encoding="utf-8")
    return p.returncode, p.stdout


def make_inputs(orig):
    sample = os.path.join(HERE, "sample")
    if not os.path.isdir(sample):
        run(orig, HERE, "sample-data --out sample")
    clean = os.path.join(HERE, "clean")
    os.makedirs(os.path.join(clean, "policies"), exist_ok=True)
    for name in ("conflict-of-interest.md", "whistleblower.md"):
        shutil.copy(os.path.join(sample, "policies", name), os.path.join(clean, "policies", name))
    with open(os.path.join(sample, "register.csv"), encoding="utf-8") as f:
        keep = [ln for ln in f if ln.startswith(("policy_id", "POL-001", "POL-002"))]
    with open(os.path.join(clean, "register.csv"), "w", encoding="utf-8", newline="\n") as f:
        f.writelines(keep)
    with open(os.path.join(sample, "grants.csv"), encoding="utf-8") as f:
        keep = [ln for ln in f if ln.startswith(("grant_id", "G-100,Demo Community Fund,conflict",
                                                  "G-100,Demo Community Fund,whistle"))]
    with open(os.path.join(clean, "grants.csv"), "w", encoding="utf-8", newline="\n") as f:
        f.writelines(keep)


def main():
    orig = os.path.abspath(sys.argv[1])
    make_inputs(orig)
    total = 0
    for case, cmds in CASES.items():
        cdir = os.path.join(HERE, case)
        exp = os.path.join(cdir, "expected")
        os.makedirs(exp, exist_ok=True)
        lines = []
        for name, args in cmds:
            code, out = run(orig, cdir, args)
            with open(os.path.join(exp, name + ".out"), "w", encoding="utf-8", newline="\n") as f:
                f.write(out)
            if "--out" in args:
                outdir = os.path.join(cdir, "out")
                shutil.move(os.path.join(outdir, "register.csv"), os.path.join(exp, name + ".csv"))
                os.rmdir(outdir)
            lines.append(f"{name} {code} {args}")
            total += 1
        with open(os.path.join(cdir, "commands.txt"), "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(lines) + "\n")
    print(f"Wrote {total} golden outputs.")


if __name__ == "__main__":
    main()

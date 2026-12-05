# Golden files

The original Python tool (`nonprofit-policy-control`) made every file in `*/expected/`. The port must give the same text.

- `clean/`: two clean policies, a register, and a grants file. Every command exits 0.
- `sample/`: the synthetic sample of the original (`sample-data`), with planted defects. Also the `demo` output.
- `edge/`: hand-made edge cases. A file with a byte order mark and CRLF line ends, quoted values, a heading inside
  a code fence, numbered headings, an unclosed front matter block, a leap-day due date, a review due today and one
  due yesterday, a duplicate register row, a blank register line, a custom profile with an optional section and a
  reference pattern without a group, topic names with mixed case and non-ASCII letters, `|` in an owner name,
  `--window 0`, `--register=FILE`, and a `register` command.

`commands.txt` has one line per command: `<name> <exit code> <arguments>`. The test runs each command in the case
folder and compares stdout with `expected/<name>.out`. When a command has `--out`, the test also compares the
written register with `expected/<name>.csv`.

To make the files again, run this from the port folder with the original folder as the argument:

```
python golden/make_golden.py ../nonprofit-policy-control
```

All data is synthetic.

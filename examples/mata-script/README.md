# Mata Script examples

Small scripts, one feature each, for the [`mata` command](../../docs/src/cli.md) and the
[Mata Script language](../../docs/src/script-language.md). [`../rmc/`](../rmc/README.md) has larger ones: regular
model checking.

| Script                            | Shows                                                  |
| --------------------------------- | ------------------------------------------------------ |
| [`01-first-steps.matasc`]         | automata from regular expressions, `check`, `echo`     |
| [`02-inputs-and-params.matasc`]   | `declare-input`, `declare-param`, `--input`, `--param` |
| [`03-functions-and-lists.matasc`] | `define` with parameters, `lambda`, `list:map`, `->`   |
| [`04-transducers.matasc`]         | applying a transducer from a file to a language        |
| [`05-loops.matasc`]               | `loop` and `recur`                                     |

[`01-first-steps.matasc`]: 01-first-steps.matasc
[`02-inputs-and-params.matasc`]: 02-inputs-and-params.matasc
[`03-functions-and-lists.matasc`]: 03-functions-and-lists.matasc
[`04-transducers.matasc`]: 04-transducers.matasc
[`05-loops.matasc`]: 05-loops.matasc

The automata the scripts read are in [`automata/`](automata). Run one from this directory:

```shell
mata script run 01-first-steps.matasc
mata script run 02-inputs-and-params.matasc automata/keywords.mata automata/identifiers.mata
```

## Checking the examples

Every script has the expected output of its runs in `NAME.out`. A `; run: ARGUMENTS` line in a script is one run, with
ARGUMENTS after the script on the command line; a script without one runs once without arguments. From the repository
root:

```shell
just examples::mata-script::check            # builds `mata`, then runs every example and compares the outputs
examples/mata-script/run.sh --mata PATH      # the same with a given `mata` command
examples/mata-script/run.sh --update         # writes the current outputs into the .out files
```

A new example is a `NAME.matasc` file, its `; run:` lines if it takes arguments, and the `NAME.out` that
`examples/mata-script/run.sh --update NAME.matasc` (from the repository root) writes, once its output is checked by
hand.

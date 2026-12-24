#!/usr/bin/env bash

set -e

export NO_COLOR=1
RUST_PARALLEL="./target/debug/rust-parallel"
VERSION=$($RUST_PARALLEL -V | cut -f2 -d' ')

echo "# rust-parallel Manual (version $VERSION)"

echo '
## Contents

1. [Command line options](#command-line-options)
1. [Input](#input)
   1. [Commands from arguments](#commands-from-arguments)
   1. [Automatic variables](#automatic-variables)
   1. [Commands from stdin](#commands-from-stdin)
   1. [Initial arguments on the command line](#initial-arguments-on-the-command-line)
   1. [Multiple input sources](#multiple-input-sources)
   1. [Pipe mode](#pipe-mode)
1. [Regular expressions](#regular-expressions)
   1. [Named capture groups](#named-capture-groups)
   1. [Numbered capture groups](#numbered-capture-groups)
   1. [Special characters](#special-characters)
1. [Execution](#execution)
   1. [Parallelism](#parallelism)
   1. [Output order](#output-order)
   1. [Timeout](#timeout)
   1. [Error handling](#error-handling)
   1. [Path cache](#path-cache)
1. [Shell mode](#shell-mode)
   1. [Shell commands](#shell-commands)
   1. [Bash functions](#bash-functions)
   1. [Shell quoting](#shell-quoting)
1. [Diagnostics](#diagnostics)
   1. [Dry run](#dry-run)
   1. [Debug logging](#debug-logging)
   1. [Progress bar](#progress-bar)
'

echo '## Command line options

Run `rust-parallel --help` to list all options:
'

echo '```
$ rust-parallel --help'
$RUST_PARALLEL --help
echo '```'

echo '
## Input

`rust-parallel` can read commands or arguments from the command line, from stdin, or from files.'

echo '
### Commands from arguments

The `:::` separator runs the [Cartesian product](https://en.wikipedia.org/wiki/Cartesian_product) of the argument groups that follow it, similar to `:::` in GNU Parallel.
'

echo '```
$ rust-parallel echo ::: A B ::: C D ::: E F G'
$RUST_PARALLEL echo ::: A B ::: C D ::: E F G

echo '
$ rust-parallel echo hello ::: larry curly moe'
$RUST_PARALLEL echo hello ::: larry curly moe

echo '
# run gzip -k on all *.html files in the current directory
$ rust-parallel gzip -k ::: *.html
```'

echo '
### Automatic variables

When commands come from arguments, numbered variables `{0}`, `{1}`, and so on are available, one per argument group:

* `{0}` is the entire input line. `{}` is a synonym for `{0}`.
* `{1}`, `{2}`, ... are the individual argument groups.

Variables may be repeated and combined to build more complex command lines:
'

echo '```
$ rust-parallel echo entireline={} group0={0} group1={1} group2={2} group3={3} group2again={2} ::: A B ::: C D ::: E F G'
$RUST_PARALLEL echo entireline={} group0={0} group1={1} group2={2} group3={3} group2again={2} ::: A B ::: C D ::: E F G
echo '```'

echo '
Internally these variables are implemented with an auto-generated [regular expression](#regular-expressions). A regular expression specified manually overrides the generated one.

Each numbered variable also has path forms, modeled on GNU Parallel replacement strings:

| Form   | Meaning                                    |
| ------ | ------------------------------------------ |
| `{1.}`  | Last path component without its extension  |
| `{1/}`  | Basename                                   |
| `{1//}` | Directory part                             |
| `{1/.}` | Basename without its extension             |

For `{0}` the number may be omitted: `{.}`, `{/}`, `{//}`, `{/.}`. The path forms also work with a manually specified [regular expression](#regular-expressions).
'

echo '```
$ rust-parallel -k echo {} {.} {/} {//} {/.} ::: dir/file.tar.gz other/notes.txt'
$RUST_PARALLEL -k echo {} {.} {/} {//} {/.} ::: dir/file.tar.gz other/notes.txt
echo '```'

echo '
### Commands from stdin

With no command given, each line of stdin is run as a complete command:
'
echo '```
$ cat >./test <<EOL
echo hi
echo there
echo how
echo are
echo you
EOL'
cat >./test<<EOL
echo hi
echo there
echo how
echo are
echo you
EOL

echo '
$ cat test | rust-parallel'
cat test | $RUST_PARALLEL

rm -f test

echo '```'

echo '
### Initial arguments on the command line

If a command and initial arguments are given, they are prepended to each input line. Here `md5 -s` is combined with each word to form commands such as `md5 -s aal`:
'

echo '```
$ head -100 /usr/share/dict/words | rust-parallel md5 -s | head -10'
head -100 /usr/share/dict/words | $RUST_PARALLEL md5 -s | head -10
echo '```'

echo '
If the command contains `{}` or a path form such as `{.}`, the whole line replaces it as one argument instead:
'

echo '```
$ echo "dir/my file.txt" | rust-parallel echo {} {.}'
echo "dir/my file.txt" | $RUST_PARALLEL echo {} {.}
echo '```'

echo '
### Multiple input sources

By default `rust-parallel` reads from stdin only. Use `-i` one or more times to choose the inputs:

* `-i -` reads from stdin.
* `-i ./test` reads from the file `./test`.
'

echo '```'
echo '$ cat >./test <<EOL
foo
bar
baz
EOL'
cat >./test <<EOL
foo
bar
baz
EOL

echo '
$ head -5 /usr/share/dict/words | rust-parallel -i - -i ./test echo'
head -5 /usr/share/dict/words | $RUST_PARALLEL -i - -i ./test echo

rm -f test

echo '```'

echo '
### Pipe mode

The `--pipe` option enables pipe mode. Stdin is split into blocks, and each block is passed via stdin to a separate instance of the command. Instances run in parallel.

* The default block size is 1 MiB. Change it with `--block-size`.
* Blocks are split on newline boundaries by default. Use `-0`/`--null-separator` to split on null bytes instead.

Run `wc -l` on each block:
'

echo '```'
echo '$ cat /usr/share/dict/words | rust-parallel --pipe wc -l'
cat /usr/share/dict/words | $RUST_PARALLEL --pipe wc -l
echo '```'

echo '
The same, with a smaller block size of 500 KiB:
'

echo '```'
echo '$ cat /usr/share/dict/words | rust-parallel --pipe --block-size=500KiB wc -l'
cat /usr/share/dict/words | $RUST_PARALLEL --pipe --block-size=500KiB wc -l
echo '```'

echo '
## Regular expressions

Use `-r`/`--regex` to parse each input line with a regular expression.

[Named or numbered capture groups](https://docs.rs/regex/latest/regex/#grouping-and-flags) are expanded with values from the current input before the command runs.

### Named capture groups

In these examples `{url}` and `{filename}` are named capture groups, and `{}` is the entire input line.
'

echo '```'
echo -e '$ rust-parallel -r \x27(?P<url>.*),(?P<filename>.*)\x27 echo got url={url} filename={filename} ::: URL1,filename1 URL2,filename2'
$RUST_PARALLEL -r '(?P<url>.*),(?P<filename>.*)' echo got url={url} filename={filename} ::: URL1,filename1 URL2,filename2

echo
echo -e '$ rust-parallel -r \x27(?P<url>.*) (?P<filename>.*)\x27 echo got url={url} filename={filename} full input={} ::: URL1 URL2 ::: filename1 filename2'
$RUST_PARALLEL -r '(?P<url>.*) (?P<filename>.*)' echo got url={url} filename={filename} full input={} ::: URL1 URL2 ::: filename1 filename2

echo '```'

echo '
### Numbered capture groups

Here `{1}`, `{2}`, and `{3}` are numbered capture groups and `{}` is the entire input line. The input is a CSV file:
'

echo '```'
echo '$ cat >./test <<EOL
foo,bar,baz
foo2,bar2,baz2
foo3,bar3,baz3
EOL'
cat >./test <<EOL
foo,bar,baz
foo2,bar2,baz2
foo3,bar3,baz3
EOL

echo
echo -e '$ cat test | rust-parallel -r \x27(.*),(.*),(.*)\x27 echo got arg1={1} arg2={2} arg3={3} full input={}'
cat test | $RUST_PARALLEL -r '(.*),(.*),(.*)' echo got arg1={1} arg2={2} arg3={3} full input={}

echo '```'

rm -f test

echo '
### Special characters

Capture groups are replaced as exact strings, regardless of the surrounding characters. This means groups can be nested inside other `{` and `}` characters, for example when building JSON:
'

echo '```'
echo '$ cat >./test <<EOL
1,2,3
4,5,6
7,8,9
EOL'
cat >./test <<EOL
1,2,3
4,5,6
7,8,9
EOL

echo
echo -e '$ cat test | rust-parallel -r \x27(.*),(.*),(.*)\x27 echo \x27{"one":{1},"two":{2},"nested_object":{"three":{3}}}\x27'
cat test | $RUST_PARALLEL -r '(.*),(.*),(.*)' echo '{"one":{1},"two":{2},"nested_object":{"three":{3}}}'

echo '```'

rm -f test

echo '
## Execution
'

echo '### Parallelism

By default the number of simultaneous jobs equals the number of CPUs detected at run time. Override it with `-j`/`--jobs`:

* `-j5` runs up to 5 jobs at once. All the echo commands below run in parallel.
* `-j1` runs jobs sequentially.
* A `%` suffix is relative to the CPU count: `-j200%` runs twice as many jobs as CPUs and `-j50%` runs half as many. The result is always at least 1.
'

echo '```
$ rust-parallel -j5 echo ::: hi there how are you'
$RUST_PARALLEL -j5 echo ::: hi there how are you

echo '
$ rust-parallel -j1 echo ::: hi there how are you'
$RUST_PARALLEL -j1 echo ::: hi there how are you

echo '
$ rust-parallel -j200% echo ::: hi there how are you'
$RUST_PARALLEL -j200% echo ::: hi there how are you

echo '```'

echo '
### Output order

By default output is displayed as each command completes, which may differ from the input order.

With `-k`/`--keep-order`, output is displayed in input order regardless of when commands complete.
'

echo '```
$ rust-parallel -k echo ::: hi there how are you'
$RUST_PARALLEL -k echo ::: hi there how are you

echo '
$ rust-parallel -j1 -k echo ::: hi there how are you'
$RUST_PARALLEL -j1 -k echo ::: hi there how are you

echo '```'

echo '
### Timeout

Use `-t`/`--timeout-seconds` to set a per-command timeout in seconds. A timeout counts as a command failure (see [error handling](#error-handling)).
'

echo '```'

echo '$ rust-parallel -t 0.5 sleep ::: 0 3 5'
set +e
$RUST_PARALLEL -t 0.5 sleep ::: 0 3 5
RET_VAL=$?
set -e

echo '
$ echo $?'
echo $RET_VAL
echo '```'

echo '
### Error handling

The following are command failures and are logged as errors:

* Spawn error
* Timeout
* I/O error
* Non-zero exit status

By default all commands run even if some fail. When `rust-parallel` finishes, if any command failed it logs failure metrics and exits with status 1.

Below, `cat` is run on the non-existent files `A`, `B`, and `C`, so each command exits with status 1:
'

echo '```
$ rust-parallel cat ::: A B C'
set +e
$RUST_PARALLEL cat ::: A B C 2>&1
RET_VAL=$?
set -e

echo '
$ echo $?'
echo $RET_VAL
echo '```'

echo '
Use `--exit-on-error` to stop after the first failure. `rust-parallel` waits for in-progress commands to finish, then exits with status 1.
'
echo '```
$ head -100 /usr/share/dict/words | rust-parallel --exit-on-error cat'
set +e
head -100 /usr/share/dict/words | $RUST_PARALLEL --exit-on-error cat 2>&1
RET_VAL=$?
set -e

echo '
$ echo $?'
echo $RET_VAL
echo '```'

echo '
### Path cache

As commands run, their full paths are resolved with [which](https://github.com/harryfei/which-rs). Resolved paths are cached to avoid repeated lookups, which is generally [good for performance](https://github.com/aaronriekenberg/rust-parallel/wiki/Benchmarks).

Disable the cache with `--disable-path-cache`.
'

echo '## Shell mode

Use `-s` to run commands through the shell.

### Shell commands

Separate multiple statements with `;`. Environment variables, `$` expansion, nested commands, and other shell features are available:
'

echo '```'
echo -e '$ rust-parallel -s -r \x27(?P<arg1>.*) (?P<arg2>.*)\x27 \x27FOO={arg1}; BAR={arg2}; echo "FOO = ${FOO}, BAR = ${BAR}, shell pid = $$, date = $(date)"\x27 ::: A B ::: CAT DOG'
$RUST_PARALLEL -s -r '(?P<arg1>.*) (?P<arg2>.*)' 'FOO={arg1}; BAR={arg2}; echo "FOO = ${FOO}, BAR = ${BAR}, shell pid = $$, date = $(date)"' ::: A B ::: CAT DOG
echo '```'

echo '
### Bash functions

Shell mode can invoke any exported bash function. As with normal commands, functions can be called with arguments from stdin, input files, or the command line.

Define a function `logargs` that logs its arguments, and make it visible with `export -f`:
'

echo '```'

echo '$ logargs() {
  echo "logargs got $@"
}'
logargs() {
  echo "logargs got $@"
}

echo '
$ export -f logargs'
export -f logargs

echo '```'

echo '
Arguments from the command line:
'

echo '```
$ rust-parallel -s logargs ::: A B C ::: D E F'
$RUST_PARALLEL -s logargs ::: A B C ::: D E F

echo '```'

echo '
Function and arguments from stdin:
'

echo '```
$ cat >./test <<EOL
logargs hello alice
logargs hello bob
logargs hello charlie
EOL'
cat >./test <<EOL
logargs hello alice
logargs hello bob
logargs hello charlie
EOL

echo '
$ cat test | rust-parallel -s'

cat test | $RUST_PARALLEL -s
rm -f test

echo '```'

echo '
Function and initial arguments on the command line, with additional arguments from stdin:
'

echo '```
$ cat >./test <<EOL
alice
bob
charlie
EOL'
cat >./test <<EOL
alice
bob
charlie
EOL

echo '
$ cat test | rust-parallel -s logargs hello'

cat test | $RUST_PARALLEL -s logargs hello
rm -f test

echo '```'

echo '
### Shell quoting

In shell mode, `--shell-quote` escapes each argument before it is passed to the shell. Characters such as `$`, backticks, and single or double quotes are then treated as literal text.

Without `--shell-quote`, such characters are interpreted by the shell, which can cause unexpected behavior or command injection.

Consider a bash function that prints each of its arguments:
'

echo '```'

echo '$ demonstrate_shell_quote() {
  for arg in "$@"; do
    echo "arg: $arg"
  done
}'

demonstrate_shell_quote() {
  for arg in "$@"; do
    echo "arg: $arg"
  done
}

echo '
$ export -f demonstrate_shell_quote'
export -f demonstrate_shell_quote

echo '```

With `--shell-quote`, special characters are escaped and arrive intact:
'

echo '```'
echo '$ cat >./test <<'"'"'EOL'"'"'
hello$world
foo`cmd`
bar'"'"'baz'"'"'
EOL'
cat >./test <<'EOL'
hello$world
foo`cmd`
bar'baz'
EOL

echo '
$ cat test | rust-parallel -s --shell-quote demonstrate_shell_quote'
cat test | $RUST_PARALLEL -s --shell-quote demonstrate_shell_quote
echo '```'

echo '
Without `--shell-quote`, the shell interprets the special characters and errors result:
'
echo '```'
echo '$ cat test | rust-parallel -s demonstrate_shell_quote'
set +e
cat test | $RUST_PARALLEL -s demonstrate_shell_quote 2>&1 | head -20
set -e

rm -f test

echo '```'

echo '
## Diagnostics
'

echo '### Dry run

Use `--dry-run` to print the commands that would run, as info-level logs, without running them. This is useful for testing a job before running it.
'

echo '```
$ rust-parallel --dry-run echo ::: hi there how are you'
$RUST_PARALLEL --dry-run echo ::: hi there how are you
echo '```'

echo '
### Debug logging

Set `RUST_LOG=debug` to log structured details about the command line arguments and the commands being run. Enabling it while working through the examples in this manual is recommended.
'

echo '```
$ RUST_LOG=debug rust-parallel echo ::: hi there how are you | grep command_line_args | head -1'
RUST_LOG=debug $RUST_PARALLEL echo ::: hi there how are you | grep command_line_args | head -1

echo '
$ RUST_LOG=debug rust-parallel echo ::: hi there how are you | grep '"'"'command_line_args:1'"'"
RUST_LOG=debug $RUST_PARALLEL echo ::: hi there how are you | grep 'command_line_args:1'
echo '```'

echo '
In [pipe mode](#pipe-mode), debug logs also show the stdin line ranges and block size of each command:
'
echo '```'
echo '$ cat /usr/share/dict/words | RUST_LOG=debug rust-parallel --pipe wc -l | grep spawned'
cat /usr/share/dict/words | RUST_LOG=debug $RUST_PARALLEL --pipe wc -l | grep spawned
echo '```'

echo '
### Progress bar

Use `-p`/`--progress-bar` to show a graphical progress bar.

It works best for commands that run for at least a few seconds and write nothing to stdout or stderr. Use `-d all` to discard all command output.

Choose a style with the `PROGRESS_STYLE` environment variable. The default is `light_bg`.

| Style      | Best for                           | Appearance                         |
| ---------- | ---------------------------------- | ---------------------------------- |
| `light_bg` | Light terminal backgrounds         | Colors, spinner, steady tick       |
| `dark_bg`  | Dark terminal backgrounds          | Colors, spinner, steady tick       |
| `simple`   | Simple or non-ANSI terminals, jobs | No colors, spinner, or steady tick |

`light_bg`:

![light_bg](https://github.com/aaronriekenberg/rust-parallel/blob/main/screenshots/light_background_progress_bar.png)

`dark_bg`:

![dark_bg](https://github.com/aaronriekenberg/rust-parallel/blob/main/screenshots/dark_background_progress_bar.png)

`simple`:

![simple](https://github.com/aaronriekenberg/rust-parallel/blob/main/screenshots/simple_progress_bar.png)'

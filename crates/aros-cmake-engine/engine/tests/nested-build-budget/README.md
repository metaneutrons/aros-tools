# Nested build-budget process-boundary probe

This isolated fixture tests whether one GNU Make FIFO jobserver budget is
actually shared across a root Ninja build, a nested CMake/Ninja build, and a
nested GNU Make build. It runs only short Python workers; it does not compile
or configure project source code. Every invocation creates a new retained
directory under the system temporary directory and keeps its build trees,
logs, counter, and `report.json` for inspection.

The runner requires explicit executable paths. For a shared-bound probe:

```sh
python3 runner.py --mode shared --jobs 3 \
  --cmake /opt/homebrew/bin/cmake \
  --ninja /opt/homebrew/bin/ninja \
  --gmake /opt/homebrew/bin/gmake \
  --python /opt/homebrew/bin/python3
```

Then run the controlled counterprobe with the same paths and `--mode counter`.
The expected outcomes are:

- `shared`: exit 0 only when every worker completes, each sees the FIFO
  jobserver in `MAKEFLAGS`, and measured worker concurrency is at most `N`.
- `counter`: exit 42 when every worker completes and the measured peak exceeds
  `N`. That nonzero exit is the expected qualification signal: the child
  CMake build is deliberately given `--parallel N`, which makes its Ninja
  invocation use a separate explicit limit instead of joining the shared
  pool. Exit 1 means the counterexample did not qualify (or fixture setup/build
  failed).

The top-level GNU Make is invoked with `-jN --jobserver-style=fifo`. Its
recursive-marked recipe runs root Ninja without `-j`; root Ninja runs two
root-level workers plus sibling nested-build commands. In shared mode the
nested CMake build and nested GNU Make receive no explicit job count and must
share the FIFO pool. The counterprobe changes only the nested CMake build's
parallel argument; the nested GNU Make remains a shared-pool participant.
Each Python worker updates the same JSON counter while holding an exclusive
`flock`, so the reported peak is measured process overlap rather than inferred
from build-tool flags.

The runner removes inherited `MAKEFLAGS`, `MFLAGS`, `GNUMAKEFLAGS`, and
`CMAKE_BUILD_PARALLEL_LEVEL` only from the subprocess environment it creates
for this fixture. This makes the synthetic root pool deterministic; it does
not establish the production policy for explicit user environment overrides.
Processes have an overall timeout. On timeout, the runner signals only the
owned subprocess session and retains its output for diagnosis.

This is feasibility evidence, not an accepted production design or issue 313
completion. The experiment covers only the installed tools reported in
`report.json`; it makes no claim about Meson or other generators.

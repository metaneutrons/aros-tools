#!/usr/bin/env python3
"""Bounded synthetic process-boundary probe for nested build schedulers."""

from __future__ import annotations

import argparse
import json
import os
import re
import shlex
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any


COUNTER_EXIT_CODE = 42
ENV_TO_CLEAR = (
    "MAKEFLAGS",
    "MFLAGS",
    "GNUMAKEFLAGS",
    "CMAKE_BUILD_PARALLEL_LEVEL",
)


WORKER_SOURCE = r'''#!/usr/bin/env python3
from __future__ import annotations

import argparse
import fcntl
import json
import os
import signal
import time
from pathlib import Path


STOP_SIGNAL = None


def request_stop(signum, _frame):
    global STOP_SIGNAL
    STOP_SIGNAL = signum


def update_counter(lock_path, counter_path, mutate):
    with Path(lock_path).open("a+") as lock_file:
        fcntl.flock(lock_file.fileno(), fcntl.LOCK_EX)
        try:
            with Path(counter_path).open("r+") as counter_file:
                state = json.load(counter_file)
                mutate(state)
                counter_file.seek(0)
                json.dump(state, counter_file, sort_keys=True)
                counter_file.write("\n")
                counter_file.truncate()
                counter_file.flush()
                os.fsync(counter_file.fileno())
        finally:
            fcntl.flock(lock_file.fileno(), fcntl.LOCK_UN)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--counter", required=True)
    parser.add_argument("--lock", required=True)
    parser.add_argument("--name", required=True)
    parser.add_argument("--seconds", required=True, type=float)
    args = parser.parse_args()

    signal.signal(signal.SIGTERM, request_stop)
    signal.signal(signal.SIGINT, request_stop)
    now_ns = time.monotonic_ns()
    makeflags = os.environ.get("MAKEFLAGS", "")
    fifo_seen = "--jobserver-auth=fifo:" in makeflags

    def start(state):
        state["active"] += 1
        state["peak"] = max(state["peak"], state["active"])
        state["workers"][args.name] = {
            "pid": os.getpid(),
            "started_monotonic_ns": now_ns,
            "finished_monotonic_ns": None,
            "fifo_jobserver_seen": fifo_seen,
            "status": "running",
        }

    update_counter(args.lock, args.counter, start)
    deadline = time.monotonic() + args.seconds
    while STOP_SIGNAL is None:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        time.sleep(min(remaining, 0.05))

    end_ns = time.monotonic_ns()
    status = "complete" if STOP_SIGNAL is None else f"signal_{STOP_SIGNAL}"

    def finish(state):
        state["active"] -= 1
        worker = state["workers"][args.name]
        worker["finished_monotonic_ns"] = end_ns
        worker["status"] = status

    update_counter(args.lock, args.counter, finish)
    print(f"worker {args.name}: {status}; fifo_jobserver_seen={fifo_seen}", flush=True)
    return 0 if STOP_SIGNAL is None else 128 + STOP_SIGNAL


if __name__ == "__main__":
    raise SystemExit(main())
'''


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=("shared", "counter"), required=True)
    parser.add_argument("--jobs", type=int, default=3)
    parser.add_argument("--cmake", required=True, help="absolute CMake executable path")
    parser.add_argument("--ninja", required=True, help="absolute Ninja executable path")
    parser.add_argument("--gmake", required=True, help="absolute GNU Make executable path")
    parser.add_argument("--python", required=True, help="absolute Python 3 executable path")
    parser.add_argument("--timeout-seconds", type=float, default=35.0)
    return parser.parse_args()


def executable_path(value: str, label: str) -> str:
    candidate = Path(value)
    if not candidate.is_absolute():
        raise ValueError(f"{label} path must be absolute: {value}")
    resolved = candidate.resolve(strict=True)
    if not resolved.is_file() or not os.access(resolved, os.X_OK):
        raise ValueError(f"{label} is not an executable file: {value}")
    return str(resolved)


def run_version(path: str, args: list[str], env: dict[str, str], deadline: float) -> str:
    remaining = deadline - time.monotonic()
    if remaining <= 0:
        raise TimeoutError("overall deadline elapsed before tool version probe")
    completed = subprocess.run(
        [path, *args],
        check=True,
        capture_output=True,
        text=True,
        timeout=min(5.0, remaining),
        env=env,
    )
    return completed.stdout.strip().splitlines()[0]


def version_tuple(version_line: str) -> tuple[int, ...]:
    match = re.search(r"\d+(?:\.\d+)+", version_line)
    if match is None:
        raise ValueError(f"cannot parse tool version from: {version_line}")
    return tuple(int(part) for part in match.group(0).split("."))


def cmake_arg(value: str | Path) -> str:
    text = str(value)
    delimiter = "=="
    while f"]{delimiter}]" in text:
        delimiter += "="
    return f"[{delimiter}[{text}]{delimiter}]"


def worker_command(
    python: str,
    worker: Path,
    counter: Path,
    lock: Path,
    name: str,
    seconds: float,
) -> list[str]:
    return [
        python,
        str(worker),
        "--counter",
        str(counter),
        "--lock",
        str(lock),
        "--name",
        name,
        "--seconds",
        f"{seconds:.2f}",
    ]


def cmake_target(name: str, command: list[str]) -> str:
    encoded = " ".join(cmake_arg(argument) for argument in command)
    return f"add_custom_target({name} COMMAND {encoded} VERBATIM)"


def write_projects(
    run_dir: Path,
    args: argparse.Namespace,
    tools: dict[str, str],
    worker: Path,
    counter: Path,
    lock: Path,
) -> tuple[Path, Path, Path, Path]:
    child_source = run_dir / "child-source"
    child_build = run_dir / "child-build"
    root_source = run_dir / "root-source"
    root_build = run_dir / "root-build"
    child_source.mkdir()
    root_source.mkdir()

    child_targets = [
        cmake_target(
            f"child_worker_{index}",
            worker_command(
                tools["python"], worker, counter, lock, f"child-cmake-{index}", 0.55
            ),
        )
        for index in range(1, 5)
    ]
    child_deps = " ".join(f"child_worker_{index}" for index in range(1, 5))
    child_cmake = "\n".join(
        [
            "cmake_minimum_required(VERSION 3.12)",
            "project(NestedBudgetChild NONE)",
            *child_targets,
            "add_custom_target(child_work ALL)",
            f"add_dependencies(child_work {child_deps})",
            "",
        ]
    )
    (child_source / "CMakeLists.txt").write_text(child_cmake, encoding="utf-8")

    root_targets = [
        cmake_target(
            "root_worker_slow",
            worker_command(tools["python"], worker, counter, lock, "root-ninja-slow", 2.4),
        ),
        cmake_target(
            "root_worker_short",
            worker_command(tools["python"], worker, counter, lock, "root-ninja-short", 0.2),
        ),
    ]
    child_command = [tools["cmake"], "--build", str(child_build)]
    if args.mode == "counter":
        child_command.extend(["--parallel", str(args.jobs)])
    child_target = cmake_target("nested_cmake", child_command)

    makefile = run_dir / "nested-workers.mk"
    make_targets = [f"worker_{index}" for index in range(1, 5)]
    make_text = [".PHONY: all " + " ".join(make_targets), "all: " + " ".join(make_targets)]
    for index, target in enumerate(make_targets, start=1):
        command = worker_command(
            tools["python"], worker, counter, lock, f"child-make-{index}", 0.55
        )
        make_text.extend([f"{target}:", f"\t{shlex.join(command)}"])
    makefile.write_text("\n".join(make_text) + "\n", encoding="utf-8")

    nested_make_command = [tools["gmake"], "-f", str(makefile), "all"]
    nested_make_target = cmake_target("nested_make", nested_make_command)
    root_dependencies = " ".join(
        ["root_worker_slow", "root_worker_short", "nested_cmake", "nested_make"]
    )
    root_cmake = "\n".join(
        [
            "cmake_minimum_required(VERSION 3.12)",
            "project(NestedBudgetRoot NONE)",
            *root_targets,
            child_target,
            nested_make_target,
            "add_custom_target(root_work ALL)",
            f"add_dependencies(root_work {root_dependencies})",
            "",
        ]
    )
    (root_source / "CMakeLists.txt").write_text(root_cmake, encoding="utf-8")
    return child_source, child_build, root_source, root_build


def write_driver_makefile(run_dir: Path, tools: dict[str, str], root_build: Path,
                          worker: Path, counter: Path, lock: Path) -> Path:
    driver = run_dir / "root-driver.mk"
    guard = shlex.join(
        worker_command(tools["python"], worker, counter, lock, "root-make-guard", 8.0)
    )
    root_ninja = shlex.join([tools["ninja"], "-C", str(root_build)])
    driver.write_text(
        ".PHONY: all root_guard root_ninja\n"
        "all: root_guard root_ninja\n"
        f"root_guard:\n\t{guard}\n"
        f"root_ninja:\n\t+{root_ninja}\n",
        encoding="utf-8",
    )
    return driver


def run_logged(
    label: str,
    argv: list[str],
    cwd: Path,
    env: dict[str, str],
    log_path: Path,
    deadline: float,
) -> dict[str, Any]:
    remaining = deadline - time.monotonic()
    record: dict[str, Any] = {
        "label": label,
        "argv": argv,
        "cwd": str(cwd),
        "log": str(log_path),
        "timed_out": False,
        "exit_code": None,
    }
    if remaining <= 0:
        record["timed_out"] = True
        record["error"] = "overall deadline elapsed before process start"
        return record

    started = time.monotonic()
    with log_path.open("wb") as log_file:
        process = subprocess.Popen(
            argv,
            cwd=cwd,
            env=env,
            stdout=log_file,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        )
        try:
            record["exit_code"] = process.wait(timeout=remaining)
        except subprocess.TimeoutExpired:
            record["timed_out"] = True
            record["termination"] = "SIGTERM then SIGKILL to this owned process group only"
            try:
                os.killpg(process.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                record["exit_code"] = process.wait(timeout=2.0)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                record["exit_code"] = process.wait(timeout=2.0)
    record["elapsed_seconds"] = round(time.monotonic() - started, 3)
    return record


def counter_state(counter: Path) -> dict[str, Any]:
    return json.loads(counter.read_text(encoding="utf-8"))


def configure_command(cmake: str, ninja: str, source: Path, build: Path) -> list[str]:
    return [
        cmake,
        "-S",
        str(source),
        "-B",
        str(build),
        "-G",
        "Ninja",
        f"-DCMAKE_MAKE_PROGRAM:FILEPATH={ninja}",
    ]


def main() -> int:
    args = parse_args()
    if args.jobs < 2:
        print("--jobs must be at least 2 for this overlap probe", file=sys.stderr)
        return 1
    if args.timeout_seconds <= 0 or args.timeout_seconds >= 60:
        print("--timeout-seconds must be greater than 0 and less than 60", file=sys.stderr)
        return 1

    tools = {
        "cmake": executable_path(args.cmake, "CMake"),
        "ninja": executable_path(args.ninja, "Ninja"),
        "gmake": executable_path(args.gmake, "GNU Make"),
        "python": executable_path(args.python, "Python"),
    }
    fixture_env = os.environ.copy()
    for name in ENV_TO_CLEAR:
        fixture_env.pop(name, None)

    run_dir = Path(tempfile.mkdtemp(prefix="nested-build-budget-")).resolve()
    counter = run_dir / "worker-counter.json"
    lock = run_dir / "worker-counter.lock"
    counter.write_text(
        json.dumps({"active": 0, "peak": 0, "workers": {}}, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    lock.touch()
    worker = run_dir / "worker.py"
    worker.write_text(WORKER_SOURCE, encoding="utf-8")

    deadline = time.monotonic() + args.timeout_seconds
    report: dict[str, Any] = {
        "mode": args.mode,
        "jobs": args.jobs,
        "run_directory_retained": str(run_dir),
        "tools": tools,
        "inherited_environment_variables_cleared_in_fixture_only": list(ENV_TO_CLEAR),
        "overall_timeout_seconds": args.timeout_seconds,
        "commands": [],
        "expected_counter_exit_code": COUNTER_EXIT_CODE if args.mode == "counter" else None,
    }
    exit_code = 1

    try:
        report["tool_versions"] = {
            "cmake": run_version(tools["cmake"], ["--version"], fixture_env, deadline),
            "ninja": run_version(tools["ninja"], ["--version"], fixture_env, deadline),
            "gmake": run_version(tools["gmake"], ["--version"], fixture_env, deadline),
            "python": run_version(tools["python"], ["--version"], fixture_env, deadline),
        }
        if version_tuple(report["tool_versions"]["ninja"]) < (1, 13):
            raise RuntimeError("Ninja 1.13 or later is required for POSIX FIFO jobserver use")
        if version_tuple(report["tool_versions"]["gmake"]) < (4, 4):
            raise RuntimeError("GNU Make 4.4 or later is required for POSIX FIFO jobserver use")

        child_source, child_build, root_source, root_build = write_projects(
            run_dir, args, tools, worker, counter, lock
        )
        driver = write_driver_makefile(run_dir, tools, root_build, worker, counter, lock)

        for label, command, cwd in (
            (
                "configure-child",
                configure_command(tools["cmake"], tools["ninja"], child_source, child_build),
                run_dir,
            ),
            (
                "configure-root",
                configure_command(tools["cmake"], tools["ninja"], root_source, root_build),
                run_dir,
            ),
        ):
            record = run_logged(
                label, command, cwd, fixture_env, run_dir / f"{label}.log", deadline
            )
            report["commands"].append(record)
            if record["exit_code"] != 0 or record["timed_out"]:
                raise RuntimeError(f"{label} failed or timed out; see {record['log']}")

        build_command = [
            tools["gmake"],
            f"-j{args.jobs}",
            "--jobserver-style=fifo",
            "-f",
            str(driver),
            "all",
        ]
        build_record = run_logged(
            "root-gmake-fifo-build",
            build_command,
            run_dir,
            fixture_env,
            run_dir / "root-gmake-fifo-build.log",
            deadline,
        )
        report["commands"].append(build_record)
        report["build_exit_code"] = build_record["exit_code"]
        if build_record["exit_code"] != 0 or build_record["timed_out"]:
            raise RuntimeError("root GNU Make/Ninja build failed or timed out")

        state = counter_state(counter)
        report["worker_state"] = state
        expected_workers = 2 + 4 + 4 + 1
        workers = state["workers"]
        all_complete = (
            len(workers) == expected_workers
            and state["active"] == 0
            and all(worker_record["status"] == "complete" for worker_record in workers.values())
        )
        all_fifo = all(
            worker_record["fifo_jobserver_seen"] for worker_record in workers.values()
        )
        report["worker_count_expected"] = expected_workers
        report["all_workers_complete"] = all_complete
        report["all_workers_saw_fifo_jobserver"] = all_fifo
        report["peak_active_workers"] = state["peak"]

        if args.mode == "shared":
            passed = all_complete and all_fifo and state["peak"] <= args.jobs
            report["result"] = "shared_fifo_bound_observed" if passed else "shared_probe_failed"
            exit_code = 0 if passed else 1
        else:
            detected = all_complete and all_fifo and state["peak"] > args.jobs
            report["result"] = (
                "expected_oversubscription_detected"
                if detected
                else "counterprobe_did_not_qualify"
            )
            exit_code = COUNTER_EXIT_CODE if detected else 1
    except Exception as error:  # keep the retained report useful on any failure
        report["result"] = "runner_error_or_build_failure"
        report["error"] = f"{type(error).__name__}: {error}"

    report["runner_exit_code"] = exit_code
    report_path = run_dir / "report.json"
    report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(
        json.dumps(
            {
                "result": report.get("result"),
                "mode": args.mode,
                "jobs": args.jobs,
                "peak_active_workers": report.get("peak_active_workers"),
                "runner_exit_code": exit_code,
                "run_directory_retained": str(run_dir),
                "report": str(report_path),
            },
            sort_keys=True,
        ),
        flush=True,
    )
    return exit_code


if __name__ == "__main__":
    raise SystemExit(main())

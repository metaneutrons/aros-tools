use super::*;
use std::fs;
use std::io::Read as _;
use std::os::unix::fs::PermissionsExt as _;

fn choose(explicit: Option<usize>, level: Option<&str>, make: Option<&str>) -> Result<Request> {
    select(explicit, level.map(OsStr::new), make.map(OsStr::new), 8)
}

#[test]
fn the_explicit_count_wins_then_the_cmake_level_then_the_calling_make() {
    let make = Some(" -j7 --jobserver-auth=fifo:/tmp/GMfifo1 -- X=1");
    assert_eq!(choose(Some(3), Some("5"), make).unwrap(), Request::Own(3));
    assert_eq!(choose(None, Some("5"), make).unwrap(), Request::Own(5));
    assert_eq!(
        choose(None, Some(""), make).unwrap(),
        Request::Inherited {
            jobs: 7,
            fifo: "/tmp/GMfifo1".into()
        }
    );
    assert_eq!(choose(None, None, None).unwrap(), Request::Own(8));
    // Ninja cannot use the file descriptors of an older make.
    let descriptors = Some(" -j7 --jobserver-auth=3,4");
    assert_eq!(choose(None, None, descriptors).unwrap(), Request::Own(8));
    for level in ["0", "-1", "four"] {
        assert!(choose(None, Some(level), None).is_err(), "{level}");
    }
}

#[test]
fn only_ninja_1_13_and_newer_share_jobs() {
    for version in ["1.13.0\n", "1.13.2.git.kitware", "2.0"] {
        assert!(version_shares_jobs(version), "{version}");
    }
    for version in ["1.12.1\n", "1.9", "", "ninja"] {
        assert!(!version_shares_jobs(version), "{version}");
    }
}

#[test]
fn the_pool_holds_a_token_for_every_job_but_the_first() {
    for jobs in [1, 2, 5] {
        let (fifo, pool) = create_pool(jobs).unwrap().unwrap();
        assert!(is_plain(&fifo));
        // The marker ends the read; the pool itself never reaches end of file.
        (&pool.tokens).write_all(b"!").unwrap();
        let mut content = vec![0; jobs];
        File::open(&fifo).unwrap().read_exact(&mut content).unwrap();
        assert_eq!(content, [&vec![b'+'; jobs - 1][..], b"!"].concat());
        drop(pool);
        assert!(!fifo.exists());
    }
    assert!(!is_plain(Path::new("/tmp/two words")));
    assert!(!is_plain(Path::new("/tmp/$x")));
}

/// Every worker reports the workers and the nested builds active beside it.
const WORKER: &str = r#"#!/bin/sh
mkdir "$1/active/$2.$$"
ls "$1/active" > "$1/seen/$2.$3"
sleep 0.05
rmdir "$1/active/$2.$$"
"#;

const NESTED: &str = r#"cmake_minimum_required(VERSION 3.22)
project(nested NONE)
foreach(_index RANGE 1 8)
    add_custom_target(work${_index} ALL COMMAND sh "${ROOT}/worker" "${ROOT}" ${ID} ${_index})
endforeach()
"#;

const OUTER: &str = r#"cmake_minimum_required(VERSION 3.22)
project(outer NONE)
include("${ENGINE}/NestedJobs.cmake")
aros_nested_build_pool(_pool)
foreach(_id IN ITEMS ninja1 ninja2 ninja3)
    add_custom_command(OUTPUT ${_id}
        COMMAND "${CMAKE_COMMAND}" -G Ninja "-DCMAKE_MAKE_PROGRAM=${CMAKE_MAKE_PROGRAM}"
            -S "${ROOT}/nested" -B "${ROOT}/${_id}" "-DROOT=${ROOT}" -DID=${_id}
        COMMAND "${CMAKE_COMMAND}" --build "${ROOT}/${_id}"
        ${_pool} VERBATIM)
    list(APPEND _outputs ${_id})
endforeach()
foreach(_id IN ITEMS make1 make2)
    add_custom_command(OUTPUT ${_id}
        COMMAND "${CMAKE_COMMAND}" "-DROOT=${ROOT}" -DID=${_id} "-DENGINE=${ENGINE}"
            -P "${ROOT}/make.cmake"
        ${_pool} VERBATIM)
    list(APPEND _outputs ${_id})
endforeach()
set_source_files_properties(${_outputs} PROPERTIES SYMBOLIC TRUE)
add_custom_target(nested ALL DEPENDS ${_outputs})
foreach(_index RANGE 1 12)
    add_custom_target(outer${_index} ALL COMMAND sh "${ROOT}/worker" "${ROOT}" outer ${_index})
endforeach()
"#;

const MAKE: &str = r#"include("${ENGINE}/NestedJobs.cmake")
find_program(_make NAMES gmake make REQUIRED)
aros_nested_make_jobs("${_make}" 4 _flags _jobs)
execute_process(COMMAND "${CMAKE_COMMAND}" -E env "MAKEFLAGS=${_flags}"
    "${_make}" ${_jobs} -f "${ROOT}/work.mk" "ROOT=${ROOT}" "ID=${ID}"
    COMMAND_ERROR_IS_FATAL ANY)
"#;

const MAKEFILE: &str = "WORK = 1 2 3 4 5 6 7 8\nall: $(WORK)\n$(WORK):\n\tsh \"$(ROOT)/worker\" \"$(ROOT)\" $(ID) $@\n";

struct Peak {
    workers: usize,
    nested_builds: usize,
    shared: bool,
}

/// Build a project with three nested Ninja and two nested make builds.
fn peak(jobs: usize, ninja: Option<&str>) -> Peak {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let engine = root.join("engine");
    aros_cmake_engine::materialize(&engine).unwrap();
    for name in ["active", "seen", "nested", "outer"] {
        fs::create_dir(root.join(name)).unwrap();
    }
    for (name, content) in [
        ("worker", WORKER),
        ("nested/CMakeLists.txt", NESTED),
        ("outer/CMakeLists.txt", OUTER),
        ("make.cmake", MAKE),
        ("work.mk", MAKEFILE),
    ] {
        fs::write(root.join(name), content).unwrap();
    }
    let build_dir = root.join("build");
    let mut configure = Command::new("cmake");
    configure
        .args(["-G", "Ninja", "-S"])
        .arg(root.join("outer"))
        .arg("-B")
        .arg(&build_dir)
        .arg(format!("-DROOT={}", root.display()))
        .arg(format!("-DENGINE={}", engine.display()));
    if let Some(script) = ninja {
        let program = root.join("ninja");
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        configure.arg(format!("-DCMAKE_MAKE_PROGRAM={}", program.display()));
    }
    run(&mut configure);

    let budget = JobBudget::create(Request::Own(jobs), &build_dir).unwrap();
    let mut build = Command::new("cmake");
    build.env(CMAKE_LEVEL, "9").arg("--build").arg(&build_dir);
    budget.apply_to(&mut build);
    run(&mut build);

    let mut peak = Peak {
        workers: 0,
        nested_builds: 0,
        shared: budget.fifo.is_some(),
    };
    let mut reports = 0;
    for entry in fs::read_dir(root.join("seen")).unwrap() {
        let content = fs::read_to_string(entry.unwrap().path()).unwrap();
        let workers = content.lines().collect::<Vec<_>>();
        let mut nested = workers
            .iter()
            .filter_map(|worker| worker.split('.').next())
            .filter(|id| *id != "outer")
            .collect::<Vec<_>>();
        nested.sort_unstable();
        nested.dedup();
        peak.workers = peak.workers.max(workers.len());
        peak.nested_builds = peak.nested_builds.max(nested.len());
        reports += 1;
    }
    assert_eq!(reports, 5 * 8 + 12, "every worker ran");
    peak
}

fn run(command: &mut Command) {
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn nested_builds_stay_within_the_common_budget() {
    for jobs in [1, 3] {
        let peak = peak(jobs, None);
        if peak.shared {
            assert!(peak.workers <= jobs, "{} of {jobs}", peak.workers);
        } else {
            assert!(peak.workers < 2 * jobs, "{} of {jobs}", peak.workers);
            assert!(peak.nested_builds <= 1);
        }
    }
}

#[test]
fn an_old_ninja_runs_one_nested_build_at_a_time() {
    let ninja = which::which("ninja").unwrap();
    let script = format!(
        "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 1.12.1; exit; }}\nexec '{}' \"$@\"\n",
        ninja.display()
    );
    let peak = peak(3, Some(&script));
    assert!(!peak.shared);
    assert!(peak.nested_builds <= 1, "{}", peak.nested_builds);
    assert!(peak.workers < 6, "{}", peak.workers);
}

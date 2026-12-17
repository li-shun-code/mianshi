use crate::process_util::resolve_executable;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HermesRuntimeSource {
    BundledResource,
    DevRuntime,
    SystemPath,
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HermesRuntimeSpec {
    pub source: HermesRuntimeSource,
    pub program: PathBuf,
    pub args: Vec<String>,
    pub hermes_home: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HermesRuntimeStatus {
    pub available: bool,
    pub source: HermesRuntimeSource,
    pub program_path: Option<String>,
    pub hermes_home: String,
    pub message: String,
}

/// Resolve isolated `HERMES_HOME` inside the app data directory so embedded Hermes
/// never collides with a user's global `~/.hermes` installation.
pub fn resolve_hermes_home(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("hermes-home")
}

fn find_in_venv_root(venv_root: &Path) -> Option<(PathBuf, Vec<String>)> {
    #[cfg(target_os = "windows")]
    let bin_dir = venv_root.join("Scripts");
    #[cfg(not(target_os = "windows"))]
    let bin_dir = venv_root.join("bin");

    #[cfg(target_os = "windows")]
    let acp_names = ["hermes-acp.exe", "hermes-acp.cmd"];
    #[cfg(not(target_os = "windows"))]
    let acp_names = ["hermes-acp"];

    for name in acp_names {
        let candidate = bin_dir.join(name);
        if candidate.is_file() {
            return Some((candidate, vec![]));
        }
    }

    #[cfg(target_os = "windows")]
    let hermes_names = ["hermes.exe", "hermes.cmd"];
    #[cfg(not(target_os = "windows"))]
    let hermes_names = ["hermes"];

    for name in hermes_names {
        let candidate = bin_dir.join(name);
        if candidate.is_file() {
            return Some((candidate, vec!["acp".to_string()]));
        }
    }

    #[cfg(target_os = "windows")]
    let py_names = ["python.exe"];
    #[cfg(not(target_os = "windows"))]
    let py_names = ["python3", "python"];

    for name in py_names {
        let candidate = bin_dir.join(name);
        if candidate.is_file() {
            return Some((
                candidate,
                vec!["-m".to_string(), "acp_adapter.entry".to_string()],
            ));
        }
    }

    None
}

/// Locate the Hermes ACP executable in priority order:
/// 1. Bundled Tauri resource (`resource_dir/hermes-runtime/venv/...`)
/// 2. Dev runtime (`dev_root/.hermes-runtime/venv/...`)
/// 3. System PATH (`hermes-acp` or `hermes acp`)
pub fn locate_hermes_runtime(
    resource_dir: Option<&Path>,
    dev_root: Option<&Path>,
    app_data_dir: &Path,
) -> Option<HermesRuntimeSpec> {
    let hermes_home = resolve_hermes_home(app_data_dir);

    if let Some(res_dir) = resource_dir {
        let bundled_venv = res_dir.join("hermes-runtime").join("venv");
        if let Some((program, args)) = find_in_venv_root(&bundled_venv) {
            return Some(HermesRuntimeSpec {
                source: HermesRuntimeSource::BundledResource,
                program,
                args,
                hermes_home,
            });
        }
    }

    if let Some(dev_dir) = dev_root {
        let dev_venv = dev_dir.join(".hermes-runtime").join("venv");
        if let Some((program, args)) = find_in_venv_root(&dev_venv) {
            return Some(HermesRuntimeSpec {
                source: HermesRuntimeSource::DevRuntime,
                program,
                args,
                hermes_home,
            });
        }
    }

    if let Some(program) = resolve_executable("hermes-acp") {
        return Some(HermesRuntimeSpec {
            source: HermesRuntimeSource::SystemPath,
            program,
            args: vec![],
            hermes_home,
        });
    }

    if let Some(program) = resolve_executable("hermes") {
        return Some(HermesRuntimeSpec {
            source: HermesRuntimeSource::SystemPath,
            program,
            args: vec!["acp".to_string()],
            hermes_home,
        });
    }

    None
}

/// Inspect runtime availability and return a UI-ready health status.
pub fn inspect_runtime_status(
    resource_dir: Option<&Path>,
    dev_root: Option<&Path>,
    app_data_dir: &Path,
) -> HermesRuntimeStatus {
    let hermes_home = resolve_hermes_home(app_data_dir);
    match locate_hermes_runtime(resource_dir, dev_root, app_data_dir) {
        Some(spec) => {
            let source_label = match spec.source {
                HermesRuntimeSource::BundledResource => "离线内置 Hermes 运行时已就绪",
                HermesRuntimeSource::DevRuntime => "开发态 .hermes-runtime 已就绪",
                HermesRuntimeSource::SystemPath => "系统 PATH 中的 hermes-acp 已就绪",
                HermesRuntimeSource::Missing => "未找到 Hermes 运行时",
            };
            HermesRuntimeStatus {
                available: true,
                source: spec.source,
                program_path: Some(spec.program.to_string_lossy().into_owned()),
                hermes_home: hermes_home.to_string_lossy().into_owned(),
                message: source_label.to_string(),
            }
        }
        None => HermesRuntimeStatus {
            available: false,
            source: HermesRuntimeSource::Missing,
            program_path: None,
            hermes_home: hermes_home.to_string_lossy().into_owned(),
            message: "未检测到内置 Hermes 运行时，请先运行 scripts/bundle-hermes-runtime.ps1 打包离线运行时".to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ls_agent_hermes_rt_{tag}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn resolve_hermes_home_isolates_under_app_data_dir() {
        let root = make_temp_dir("home");
        let home = resolve_hermes_home(&root);
        assert_eq!(home, root.join("hermes-home"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn locate_prefers_bundled_resource_over_dev_runtime() {
        let root = make_temp_dir("priority");
        let resource_dir = root.join("res");
        let dev_dir = root.join("dev");
        let app_data = root.join("data");

        #[cfg(target_os = "windows")]
        let (bundled_bin, dev_bin) = (
            resource_dir
                .join("hermes-runtime")
                .join("venv")
                .join("Scripts")
                .join("hermes-acp.exe"),
            dev_dir
                .join(".hermes-runtime")
                .join("venv")
                .join("Scripts")
                .join("hermes-acp.exe"),
        );
        #[cfg(not(target_os = "windows"))]
        let (bundled_bin, dev_bin) = (
            resource_dir
                .join("hermes-runtime")
                .join("venv")
                .join("bin")
                .join("hermes-acp"),
            dev_dir
                .join(".hermes-runtime")
                .join("venv")
                .join("bin")
                .join("hermes-acp"),
        );

        fs::create_dir_all(bundled_bin.parent().unwrap()).unwrap();
        fs::write(&bundled_bin, b"stub").unwrap();
        fs::create_dir_all(dev_bin.parent().unwrap()).unwrap();
        fs::write(&dev_bin, b"stub").unwrap();

        let spec = locate_hermes_runtime(Some(&resource_dir), Some(&dev_dir), &app_data)
            .expect("should locate bundled runtime");
        assert_eq!(spec.source, HermesRuntimeSource::BundledResource);
        assert_eq!(spec.program, bundled_bin);
        assert_eq!(spec.hermes_home, app_data.join("hermes-home"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn locate_falls_back_to_dev_runtime_when_bundled_missing() {
        let root = make_temp_dir("dev_fallback");
        let dev_dir = root.join("dev");
        let app_data = root.join("data");

        #[cfg(target_os = "windows")]
        let dev_python = dev_dir
            .join(".hermes-runtime")
            .join("venv")
            .join("Scripts")
            .join("python.exe");
        #[cfg(not(target_os = "windows"))]
        let dev_python = dev_dir
            .join(".hermes-runtime")
            .join("venv")
            .join("bin")
            .join("python");

        fs::create_dir_all(dev_python.parent().unwrap()).unwrap();
        fs::write(&dev_python, b"stub").unwrap();

        let spec = locate_hermes_runtime(None, Some(&dev_dir), &app_data)
            .expect("should fall back to dev python -m acp_adapter.entry");
        assert_eq!(spec.source, HermesRuntimeSource::DevRuntime);
        assert_eq!(spec.program, dev_python);
        assert_eq!(spec.args, vec!["-m", "acp_adapter.entry"]);

        let status = inspect_runtime_status(None, Some(&dev_dir), &app_data);
        assert!(status.available);
        assert_eq!(status.source, HermesRuntimeSource::DevRuntime);

        let _ = fs::remove_dir_all(&root);
    }
}

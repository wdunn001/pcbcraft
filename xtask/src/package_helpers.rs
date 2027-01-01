//! Tests of `.github/scripts/check-helpers.sh`, which fails a desktop package that lacks
//! `pcbcraft-cli` beside the app, and of the workflows that call it.
//!
//! See also: .github/workflows/build-dist.yml, packaging/linux/flatpak-bundle.sh.

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    type TestResult = Result<(), String>;

    fn text(error: std::io::Error) -> String {
        error.to_string()
    }

    fn check(package: &Path) -> Result<bool, String> {
        let script = crate::root()?.join(".github/scripts/check-helpers.sh");
        let output = Command::new("bash")
            .arg(script)
            .arg(package)
            .output()
            .map_err(text)?;
        Ok(output.status.success())
    }

    fn program(folder: &Path, name: &str, mode: u32) -> TestResult {
        std::fs::create_dir_all(folder).map_err(text)?;
        let path = folder.join(name);
        std::fs::write(&path, b"program").map_err(text)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).map_err(text)
    }

    fn packed(tree: &Path) -> Result<PathBuf, String> {
        let archive = tree.with_extension("tar.gz");
        let status = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(tree)
            .arg(".")
            .status()
            .map_err(text)?;
        if status.success() {
            Ok(archive)
        } else {
            Err("tar failed".into())
        }
    }

    #[test]
    fn a_package_with_the_cli_beside_the_app_passes() -> TestResult {
        let dir = tempfile::tempdir().map_err(text)?;
        for (folder, ext) in [
            ("linux/usr/bin", ""),
            ("mac/PCBCraft.app/Contents/MacOS", ""),
            ("windows/PCBCraft", ".exe"),
        ] {
            let tree = dir.path().join(folder);
            program(&tree, &format!("pcbcraft{ext}"), 0o755)?;
            program(&tree, &format!("pcbcraft-cli{ext}"), 0o755)?;
            assert!(check(&tree)?, "{folder}");
            assert!(check(&packed(&tree)?)?, "{folder} packed");
        }
        Ok(())
    }

    #[test]
    fn a_package_missing_the_cli_beside_the_app_fails() -> TestResult {
        let dir = tempfile::tempdir().map_err(text)?;
        // The CLI is in the package, but not where the app looks for it.
        let elsewhere = dir.path().join("elsewhere");
        program(
            &elsewhere.join("PCBCraft.app/Contents/MacOS"),
            "pcbcraft",
            0o755,
        )?;
        program(&elsewhere.join("bin"), "pcbcraft-cli", 0o755)?;
        assert!(!check(&elsewhere)?);
        assert!(!check(&packed(&elsewhere)?)?);
        let not_executable = dir.path().join("mode");
        program(&not_executable, "pcbcraft", 0o755)?;
        program(&not_executable, "pcbcraft-cli", 0o644)?;
        assert!(!check(&not_executable)?);
        let windows = dir.path().join("windows");
        program(&windows, "pcbcraft.exe", 0o755)?;
        program(&windows, "pcbcraft-cli", 0o755)?;
        assert!(!check(&windows)?);
        let empty = dir.path().join("empty");
        std::fs::create_dir_all(&empty).map_err(text)?;
        assert!(!check(&empty)?, "a package without the app is not a pass");
        assert!(!check(&dir.path().join("absent.tar.gz"))?);
        Ok(())
    }

    #[test]
    fn every_package_job_runs_the_check() -> TestResult {
        let root = crate::root()?;
        for (file, calls) in [
            (".github/workflows/build-dist.yml", 4),
            (".github/workflows/cd.yml", 1),
            ("packaging/linux/flatpak-bundle.sh", 1),
        ] {
            let source = std::fs::read_to_string(root.join(file)).map_err(text)?;
            let found = source
                .lines()
                .filter(|line| !line.trim_start().starts_with('#'))
                .filter(|line| line.contains("check-helpers.sh"))
                .count();
            assert_eq!(found, calls, "{file}");
        }
        Ok(())
    }
}

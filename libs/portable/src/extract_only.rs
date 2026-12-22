//! `--raatik-extract-only <folder>`: the elevated update worker has this program unpack itself
//! into the worker's own folder. Nothing is started, nothing cached is used and every error ends
//! with a failure, unlike the normal start, which does its best.

use crate::{
    bin_reader::{normalize_path, BinaryData, BinaryReader},
    resolve_within,
};
use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    io::Write,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
};
use windows::{
    core::{HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL},
        Security::{
            Authorization::{
                ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW,
                SDDL_REVISION_1, SE_FILE_OBJECT,
            },
            GetTokenInformation, TokenElevation, DACL_SECURITY_INFORMATION,
            OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, TOKEN_ELEVATION, TOKEN_QUERY,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

pub const ARG: &str = "--raatik-extract-only";
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

/// `args`: what follows `ARG`.
pub fn run(args: &[OsString]) -> Result<(), String> {
    let [folder] = args else {
        return Err("one folder is expected".to_owned());
    };
    if !is_elevated().map_err(|err| err.to_string())? {
        return Err("only an elevated process may unpack".to_owned());
    }
    let folder = Path::new(folder);
    check_destination(folder)?;
    if !is_admin_only(&security(folder).map_err(|err| err.to_string())?) {
        return Err("the folder does not belong to the administrators".to_owned());
    }
    extract(&BinaryReader::new()?.files, folder)
}

/// Absolute, existing, a real folder and empty: an earlier extraction is never continued.
fn check_destination(folder: &Path) -> Result<(), String> {
    if !folder.is_absolute() || folder.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err("the folder needs a full path".to_owned());
    }
    let metadata = fs::symlink_metadata(folder).map_err(|err| err.to_string())?;
    if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err("not a regular folder".to_owned());
    }
    let mut entries = fs::read_dir(folder).map_err(|err| err.to_string())?;
    if entries.next().is_some() {
        return Err("the folder is not empty".to_owned());
    }
    Ok(())
}

/// All names are checked before the first file is written.
fn extract(files: &[BinaryData], folder: &Path) -> Result<(), String> {
    let mut seen = HashSet::new();
    let mut targets = Vec::<PathBuf>::new();
    for file in files {
        let target = resolve_within(folder, &file.path)
            .filter(|_| is_plain(&file.path) && seen.insert(normalize_path(&file.path)))
            .ok_or_else(|| format!("unusable path in the package: {}", file.path))?;
        targets.push(target);
    }
    if targets.is_empty() {
        return Err("the package is empty".to_owned());
    }
    for (file, target) in files.iter().zip(&targets) {
        let failed = |err: std::io::Error| format!("{}: {err}", file.path);
        let content = file.decompress_all().map_err(failed)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(failed)?;
        }
        let mut output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(target)
            .map_err(failed)?;
        output.write_all(&content).map_err(failed)?;
    }
    Ok(())
}

/// Windows drops dots and spaces at the end of a name, so two names could be one file.
fn is_plain(path: &str) -> bool {
    path.trim_start_matches("./")
        .trim_start_matches(".\\")
        .split(['/', '\\'])
        .all(|part| !part.is_empty() && !part.ends_with(['.', ' ']))
}

/// Owned by the administrators or the system, and nobody else has any right in it.
fn is_admin_only(sddl: &str) -> bool {
    let Some((owner, dacl)) = sddl.split_once("D:") else {
        return false;
    };
    let mut rules = dacl.split('(').skip(1).peekable();
    matches!(owner, "O:BA" | "O:SY")
        && rules.peek().is_some()
        && rules.all(|rule| rule.ends_with(";;;SY)") || rule.ends_with(";;;BA)"))
}

fn security(folder: &Path) -> windows::core::Result<String> {
    let name = HSTRING::from(folder);
    let wanted = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    unsafe {
        GetNamedSecurityInfoW(
            PCWSTR(name.as_ptr()),
            SE_FILE_OBJECT,
            wanted,
            None,
            None,
            None,
            None,
            &mut descriptor,
        )
        .ok()?;
        let mut text = PWSTR::null();
        let converted = ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            wanted,
            &mut text,
            None,
        );
        LocalFree(Some(HLOCAL(descriptor.0)));
        converted?;
        let result = String::from_utf16_lossy(text.as_wide());
        LocalFree(Some(HLOCAL(text.0 as _)));
        Ok(result)
    }
}

fn is_elevated() -> windows::core::Result<bool> {
    let mut elevation = TOKEN_ELEVATION::default();
    let mut length = 0;
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let result = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as _),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        );
        CloseHandle(token)?;
        result?;
    }
    Ok(elevation.TokenIsElevated != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("raatik-packer-{}-{name}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn file(path: &str, content: &[u8]) -> BinaryData {
        let mut raw = Vec::new();
        brotli::CompressorWriter::new(&mut raw, 4096, 5, 22)
            .write_all(content)
            .unwrap();
        BinaryData {
            md5_code: Box::leak(format!("{:x}", md5::compute(content)).into_bytes().into()),
            raw: Box::leak(raw.into_boxed_slice()),
            path: path.to_owned(),
        }
    }

    fn count(folder: &Path) -> usize {
        fs::read_dir(folder).unwrap().count()
    }

    #[test]
    fn writes_exactly_the_packed_files() {
        let folder = TempDir::new("exact");
        let files = [
            file("./RaatikDesk.exe", b"program"),
            file(".\\data\\flutter_assets\\a.txt", b"text"),
            file("./raatik-payload.json", b"{}"),
        ];
        check_destination(&folder.0).unwrap();
        extract(&files, &folder.0).unwrap();
        assert_eq!(
            fs::read(folder.0.join("RaatikDesk.exe")).unwrap(),
            b"program"
        );
        let nested = folder.0.join("data/flutter_assets/a.txt");
        assert_eq!(fs::read(nested).unwrap(), b"text");
        // No meta.toml, no copy of RuntimeBroker.
        assert_eq!(count(&folder.0), 3);
        // What is there is not used again, not even by the same package.
        assert!(check_destination(&folder.0).is_err());
        assert!(extract(&files, &folder.0).is_err());
    }

    #[test]
    fn a_path_that_leaves_the_folder_writes_nothing() {
        for bad in [
            "../evil.dll",
            "./data/../../evil.dll",
            "/evil.dll",
            "\\\\server\\share\\evil.dll",
            "C:\\evil.dll",
            "C:evil.dll",
            "good.dll:stream",
            "GOOD.dll",
            "good.dll.",
            "data//x",
            "",
        ] {
            let folder = TempDir::new("escape");
            let files = [file("./good.dll", b"good"), file(bad, b"evil")];
            assert!(extract(&files, &folder.0).is_err(), "{bad}");
            assert_eq!(count(&folder.0), 0, "{bad}");
        }
    }

    #[test]
    fn a_damaged_entry_is_an_error() {
        let folder = TempDir::new("damaged");
        let content: Vec<u8> = (0..20_000u32).flat_map(|n| n.to_le_bytes()).collect();
        let mut cut = file("./cut.dll", &content);
        cut.raw = &cut.raw[..cut.raw.len() / 2];
        assert!(extract(&[cut], &folder.0).is_err());
        let mut other = file("./other.dll", b"content");
        other.md5_code = &[b'a'; 32];
        assert!(extract(&[other], &folder.0).is_err());
        assert!(extract(&[], &folder.0).is_err());
    }

    #[test]
    fn only_an_empty_real_folder_of_the_administrators_is_accepted() {
        let folder = TempDir::new("destination");
        assert!(check_destination(Path::new("relative")).is_err());
        assert!(check_destination(&folder.0.join("missing")).is_err());
        let link = folder.0.join("link");
        let real = folder.0.join("real");
        fs::create_dir(&real).unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &real])
            .output()
            .unwrap();
        assert!(made.status.success());
        assert!(check_destination(&real).is_ok());
        assert!(check_destination(&link).is_err());
        fs::remove_dir(&link).unwrap();

        // A folder of the temp directory, as seen by the real reader.
        assert!(!is_admin_only(&security(&real).unwrap()));
        assert!(is_admin_only("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"));
        assert!(is_admin_only("O:SYD:P(A;OICI;FA;;;BA)"));
        for bad in [
            "O:S-1-5-21-1-2-3-1001D:P(A;OICI;FA;;;SY)",
            "O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BU)",
            "O:BAD:(A;OICIID;0x1200a9;;;BU)",
            "O:BAD:NO_ACCESS_CONTROL",
            "O:BA",
            "",
        ] {
            assert!(!is_admin_only(bad), "{bad}");
        }
    }

    #[test]
    fn wrong_arguments_are_refused() {
        assert!(run(&[]).is_err());
        assert!(run(&["a".into(), "b".into()]).is_err());
        assert!(run(&["relative".into()]).is_err());
    }
}

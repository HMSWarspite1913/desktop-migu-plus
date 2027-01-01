#[path = "tools/bake_voice.rs"]
mod bake_voice;

fn release_version() -> (String, [u32; 3]) {
    println!("cargo:rerun-if-env-changed=MIGU_VERSION");
    let version =
        std::env::var("MIGU_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
    let (core, suffix) = match version.split_once('-') {
        Some((core, suffix)) => (core, Some(suffix)),
        None => (version.as_str(), None),
    };
    let numbers = core
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()
        .unwrap_or_else(|_| {
            panic!("MIGU_VERSION must use the X.Y.Z or X.Y.Z-plus.A.B release format, got {version:?}")
        });
    let [major, minor, patch] = numbers.as_slice() else {
        panic!("MIGU_VERSION must use the X.Y.Z or X.Y.Z-plus.A.B release format, got {version:?}");
    };
    if let Some(suffix) = suffix {
        let valid_plus = suffix
            .strip_prefix("plus.")
            .and_then(|rest| rest.split_once('.'))
            .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok());
        assert!(
            valid_plus,
            "MIGU_VERSION must use the X.Y.Z or X.Y.Z-plus.A.B release format, got {version:?}"
        );
    }
    (version, [*major, *minor, *patch])
}

fn main() {
    let (version, [major, minor, patch]) = release_version();
    println!("cargo:rustc-env=MIGU_VERSION={version}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=tools/Migu.rc");
        println!("cargo:rerun-if-changed=assets/icons/icon.ico");
        let version_macro = if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            format!(r#"MIGU_VERSION_STRING="{version}""#)
        } else {
            format!(r#"MIGU_VERSION_STRING=\"{version}\""#)
        };
        embed_resource::compile(
            "tools/Migu.rc",
            embed_resource::ParamsMacrosAndIncludeDirs(
                [
                    format!("MIGU_VERSION_MAJOR={major}"),
                    format!("MIGU_VERSION_MINOR={minor}"),
                    format!("MIGU_VERSION_PATCH={patch}"),
                    version_macro,
                ],
                ["assets/icons"],
            ),
        )
        .manifest_required()
        .expect("Failed to embed the Windows app icon");
    }
    bake_voice::bake(std::path::Path::new("."));
}

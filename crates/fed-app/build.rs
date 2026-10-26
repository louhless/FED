fn main() {
    #[cfg(windows)]
    {
        use winresource::{VersionInfo, WindowsResource};
        WindowsResource::new()
            .set("ProductName", "FED — Fast Editor :D")
            .set("FileDescription", "FED — Fast Editor :D")
            .set("ProductVersion", "Alpha 1a")
            .set("FileVersion", "Alpha 1a")
            .set("OriginalFilename", "FED.exe")
            .set("LegalCopyright", "FED contributors. Apache-2.0 license.")
            .set_version_info(VersionInfo::FILEVERSION, 1 << 32)
            .set_version_info(VersionInfo::PRODUCTVERSION, 1 << 32)
            .compile()
            .expect("compile Windows executable metadata");
    }
}

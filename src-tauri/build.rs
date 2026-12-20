fn main() {
    let attrs = tauri_build::Attributes::new();

    // v0.3.1: asInvoker so desktops and non-GIGABYTE PCs start without UAC.
    // GIGABYTE WMI GB_WMIACPI_* needs Administrator; the app offers an elevated
    // relaunch or a no-UAC Task Scheduler launcher instead.
    // The Windows manifest is ignored on non-Windows hosts, but we still
    // gate the custom manifest so local Linux cargo check stays simple.
    #[cfg(windows)]
    {
        let manifest = r#"
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency>
    <dependentAssembly>
      <assemblyIdentity
        type="win32"
        name="Microsoft.Windows.Common-Controls"
        version="6.0.0.0"
        processorArchitecture="*"
        publicKeyToken="6595b64144ccf1df"
        language="*"
      />
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false" />
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;
        let attrs = attrs.windows_attributes(tauri_build::WindowsAttributes::new().app_manifest(manifest));
        tauri_build::try_build(attrs).expect("failed to run tauri-build");
        return;
    }

    #[cfg(not(windows))]
    tauri_build::try_build(attrs).expect("failed to run tauri-build");
}

//! Native PE icon resources for Windows Explorer, without a build script.
//!
//! On x86_64-pc-windows-gnu, COFF resolves `.rva` to image-relative payload
//! addresses; directory links are offsets within .rsrc. Other targets keep the
//! runtime icon path but do not get this resource section.
//!
//! The assembly includes the original ICO bytes, while its directory/group
//! metadata is explicit: update assets/pe_icon.s when replacing the ICO, then
//! verify the linked PE's RT_ICON payloads and RT_GROUP_ICON against that asset.
//! This module does not replace the runtime loader or its fallback.
#[cfg(all(target_arch = "x86_64", target_env = "gnu"))]
core::arch::global_asm!(
    concat!(
        ".macro app_icon_bytes\n.incbin \"",
        env!("CARGO_MANIFEST_DIR"),
        "/src/assets/zalo-toast.ico\"\n.endm\n",
        include_str!("assets/pe_icon.s")
    ),
    options(raw)
);

//! Documented Windows Shell identity and relaunch properties.
use anyhow::Result;
use smiley::{desktop::wide, installation::APP_ID};
use std::path::Path;
use windows::{
    Win32::{
        Foundation::{HWND, PROPERTYKEY},
        System::{
            Com::StructuredStorage::{PROPVARIANT, PropVariantClear},
            Variant::VT_LPWSTR,
        },
        UI::Shell::{
            IShellLinkW,
            PropertiesSystem::{
                IPropertyStore, PSGetPropertyKeyFromName, SHGetPropertyStoreForWindow,
            },
            SHStrDupW, SetCurrentProcessExplicitAppUserModelID,
        },
    },
    core::{Interface, PCWSTR},
};
fn string_property(store: &IPropertyStore, name: &str, text: &str) -> Result<()> {
    let key_name = wide(name);
    let mut key = PROPERTYKEY::default();
    let value = wide(text);
    unsafe {
        PSGetPropertyKeyFromName(PCWSTR(key_name.as_ptr()), &mut key)?;
        let mut variant = PROPVARIANT::default();
        let inner = &mut *variant.Anonymous.Anonymous;
        inner.vt = VT_LPWSTR;
        // Use COM-allocated storage, exactly as InitPropVariantFromString does.
        // The caller owns the PROPVARIANT and clears it after SetValue.
        inner.Anonymous.pwszVal = SHStrDupW(PCWSTR(value.as_ptr()))?;
        let result = store.SetValue(&key, &variant);
        let cleared = PropVariantClear(&mut variant);
        result?;
        cleared?;
    }
    Ok(())
}
pub fn shortcut_identity(link: &IShellLinkW) -> Result<()> {
    let store: IPropertyStore = link.cast()?;
    string_property(&store, "System.AppUserModel.ID", APP_ID)?;
    unsafe {
        store.Commit()?;
    }
    Ok(())
}
pub fn process_identity() -> Result<()> {
    unsafe {
        SetCurrentProcessExplicitAppUserModelID(PCWSTR(wide(APP_ID).as_ptr()))?;
    }
    Ok(())
}
pub fn window_identity(h: HWND, launcher: &Path) -> Result<()> {
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(h)? };
    let path = launcher.to_string_lossy();
    string_property(
        &store,
        "System.AppUserModel.RelaunchCommand",
        &format!("\"{path}\""),
    )?;
    string_property(
        &store,
        "System.AppUserModel.RelaunchIconResource",
        &format!("{path},0"),
    )?;
    string_property(
        &store,
        "System.AppUserModel.RelaunchDisplayNameResource",
        &format!("@{path},-201"),
    )?;
    string_property(&store, "System.AppUserModel.ID", APP_ID)?;
    Ok(())
}

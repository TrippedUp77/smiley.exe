#![windows_subsystem = "windows"]
use anyhow::{Context, Result};
use serde_json::json;
use smiley::properties::{CHANGED, ControlsUnavailable, PlaybackPrefs, Sheet};
use smiley::{desktop::wide, library::*};
use smiley_media::*;
use std::sync::mpsc;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    Win32::Foundation::{HWND, RECT},
    core::{HSTRING, Interface, PCWSTR, PWSTR},
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
fn controller(hwnd: HWND, id: &str) -> Result<ICoreWebView2Controller> {
    let path = HSTRING::from(home().join("profiles").join(id).as_os_str());
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2EnvironmentCompletedHandler::wait_for_async_operation(
        Box::new(move |cb| unsafe {
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &path, None, &cb)
                .map_err(Into::into)
        }),
        Box::new(move |hr, env| {
            hr?;
            let _ = tx.send(env);
            Ok(())
        }),
    )?;
    let env = rx.recv()?.context("WebView2 runtime missing")?;
    let (tx, rx) = mpsc::channel();
    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |cb| unsafe {
            env.CreateCoreWebView2Controller(hwnd, &cb)
                .map_err(Into::into)
        }),
        Box::new(move |hr, control| {
            hr?;
            let _ = tx.send(control);
            Ok(())
        }),
    )?;
    rx.recv()?.context("Controller unavailable")
}
fn script(web: &ICoreWebView2, js: &str) {
    unsafe {
        let _ = web.ExecuteScript(PCWSTR(wide(js).as_ptr()), None);
    }
}

fn refresh(
    web: &ICoreWebView2,
    item: &Item,
    button: usize,
    preferences: &mut PlaybackPrefs,
    controls_disabled: &mut bool,
    hwnd: windows_sys::Win32::Foundation::HWND,
) -> Result<()> {
    let had_snapshot = preferences.has_snapshot();
    let (sheet, retry) = if !*controls_disabled && item.base.join("LivelyProperties.json").is_file()
    {
        match preferences.refresh(item) {
            Ok((sheet, retry)) => (Some(sheet), retry),
            Err(e) if e.is::<ControlsUnavailable>() => {
                // Import deliberately preserves invalid optional controls.
                // Keep the verified web page alive; do not rewrite its files
                // or retry a broken schema on every frame or pointer event.
                *controls_disabled = true;
                let _ = save("web-error.txt", format!(
                    "Optional controls disabled for {} ({}). Wallpaper remains playable.\n{e:#}",
                    item.info.title, item.id
                ).as_bytes());
                (None, None)
            }
            Err(e) => return Err(e),
        }
    } else {
        (None, None)
    };
    preference_retry_timer(hwnd, retry);
    // Do not repeatedly run a wallpaper's property listeners while merely
    // waiting for its saved preferences to become readable again.
    if had_snapshot && retry.is_some() && button == 0 {
        return Ok(());
    }
    let values = sheet.map_or(json!({}), Sheet::payload);
    let action = sheet
        .and_then(|s| s.fields.as_object()?.iter().nth(button.checked_sub(1)?))
        .filter(|(_, p)| p["type"] == "button")
        .map(|(k, _)| k);
    let data = serde_json::to_string(&json!([values, action]))?;
    let js = format!(
        "window.__wallApply?.(...JSON.parse({}))",
        serde_json::to_string(&data)?
    );
    script(web, &js);
    probe(web);
    Ok(())
}
fn probe(web: &ICoreWebView2) {
    if std::env::var_os("SMILEY_TEST_WEB").is_none() {
        return;
    }
    let js = r#"(()=>({title:document.title,background:document.body?.style.backgroundImage,size:[innerWidth,innerHeight,devicePixelRatio],calls:window.__wallCalls,errors:window.__wallErrors,fluids:typeof config==='object'&&config.CURL!=null?[config.CURL,config.DYE_RESOLUTION,config.BLOOM,config.BACK_COLOR,_randomSplats,config.PRESSURE,gl.drawingBufferWidth,gl.drawingBufferHeight,gl.isContextLost(),_isSleep]:null,observed:window.__testObserved}))()"#;
    unsafe {
        let _ = web.ExecuteScript(
            &HSTRING::from(js),
            &ExecuteScriptCompletedHandler::create(Box::new(|hr, json| {
                hr?;
                let _ = save("web-test.txt", json.as_bytes());
                Ok(())
            })),
        );
    }
}
fn run() -> Result<()> {
    unsafe {
        let (h, item) = create("Web")?;
        let ctrl = controller(HWND(h), &item.id)?;
        let web = ctrl.CoreWebView2()?;
        let settings = web.Settings()?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetIsWebMessageEnabled(false)?;
        web.cast::<ICoreWebView2_8>()?.SetIsMuted(true)?;
        let mut token = 0;
        let hwnd = h as usize;
        web.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut ok = windows::core::BOOL(0);
                    args.IsSuccess(&mut ok)?;
                    if ok.as_bool() {
                        smiley::control::media_ready();
                    }
                }
                PostMessageW(hwnd as _, CHANGED, 0, 0);
                Ok(())
            })),
            &mut token,
        )?;
        web.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, e| {
                if let Some(e) = e {
                    e.SetHandled(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, e| {
                if let Some(e) = e {
                    e.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
            &DownloadStartingEventHandler::create(Box::new(|_, e| {
                if let Some(e) = e {
                    e.SetCancel(true)?;
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.cast::<ICoreWebView2_18>()?
            .add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(|_, e| {
                    if let Some(e) = e {
                        e.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut token,
            )?;
        web.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, e| {
                if let Some(e) = e {
                    let mut uri = PWSTR::null();
                    e.Uri(&mut uri)?;
                    if !take_pwstr(uri).starts_with("https://wallpaper.invalid/") {
                        e.SetCancel(true)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        let api = web.cast::<ICoreWebView2_3>()?;
        api.SetVirtualHostNameToFolderMapping(
            &HSTRING::from("wallpaper.invalid"),
            &HSTRING::from(item.base.as_os_str()),
            COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS,
        )?;
        let mut js = include_str!("../bridge.js").to_owned();
        if std::env::var_os("SMILEY_TEST_WEB").is_some() {
            js.push_str(include_str!("../probe.js"));
        }
        let w = web.clone();
        AddScriptToExecuteOnDocumentCreatedCompletedHandler::wait_for_async_operation(
            Box::new(move |handler| {
                w.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(&js), &handler)
                    .map_err(Into::into)
            }),
            Box::new(|hr, _| hr),
        )?;
        let name = item
            .info
            .file_name
            .replace('\\', "/")
            .replace('%', "%25")
            .replace('#', "%23")
            .replace(' ', "%20");
        web.Navigate(&HSTRING::from(format!("https://wallpaper.invalid/{name}")))?;
        let mut visible = None;
        let mut preferences = PlaybackPrefs::default();
        let mut controls_disabled = false;
        PostMessageW(h, UPDATE, 0, 0);
        let result = pump(h, |m| {
            match m.message {
                CHANGED => {
                    refresh(
                        &web,
                        &item,
                        m.wParam,
                        &mut preferences,
                        &mut controls_disabled,
                        h,
                    )?;
                }
                WM_TIMER if m.wParam == PREFERENCES_RETRY => {
                    refresh(&web, &item, 0, &mut preferences, &mut controls_disabled, h)?;
                }
                UPDATE => {
                    let mut r = Default::default();
                    GetClientRect(h, &mut r);
                    ctrl.SetBounds(RECT {
                        left: 0,
                        top: 0,
                        right: r.right,
                        bottom: r.bottom,
                    })?;
                    let show = IsWindowVisible(h) != 0;
                    if visible != Some(show) {
                        if show {
                            api.Resume()?;
                            ctrl.SetIsVisible(true)?;
                            script(&web, "window.__wallPause?.(false)");
                        } else {
                            script(&web, "window.__wallPause?.(true)");
                            ctrl.SetIsVisible(false)?;
                            let _ = api.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(
                                |hr, _| hr,
                            )));
                        }
                        visible = Some(show);
                    }
                }
                WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP => {
                    let event = match m.message {
                        WM_LBUTTONDOWN => "mousedown",
                        WM_LBUTTONUP => "mouseup",
                        _ => "mousemove",
                    };
                    let x = m.lParam & 65535;
                    let y = (m.lParam >> 16) & 65535;
                    script(
                        &web,
                        &format!(
                            "(()=>{{let x={x}/devicePixelRatio,y={y}/devicePixelRatio;let t=document.elementFromPoint(x,y)||document;let a={{clientX:x,clientY:y,bubbles:true,buttons:'{event}'==='mousedown'?1:0,pointerType:'mouse',isPrimary:true,pointerId:1}};t.dispatchEvent(new PointerEvent('{event}'.replace('mouse','pointer'),a));t.dispatchEvent(new MouseEvent('{event}',a));if('{event}'==='mouseup')t.dispatchEvent(new MouseEvent('click',a))}})()"
                        ),
                    )
                }
                _ => {}
            }
            Ok(())
        });
        ctrl.Close()?;
        result
    }
}
fn main() {
    finish(run(), "web-error.txt")
}

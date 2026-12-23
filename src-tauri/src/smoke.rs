//! Native integration smoke, debug-only, isolated identifier and synthetic accounts.
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Manager};
fn eval(app: &AppHandle, label: &str, script: &str) -> Result<String, String> {
    let v = app.get_webview(label).ok_or("missing webview")?;
    let (tx, rx) = std::sync::mpsc::channel();
    v.eval_with_callback(script.to_string(), move |s| {
        let _ = tx.send(s);
    })
    .map_err(|e| e.to_string())?;
    rx.recv_timeout(Duration::from_secs(8))
        .map_err(|e| e.to_string())
}
fn visible(app: &AppHandle, label: &str) -> Result<bool, String> {
    let v = app.get_webview(label).ok_or("missing view")?;
    let (tx, rx) = std::sync::mpsc::channel();
    v.with_webview(move |platform| {
        let mut value = windows::core::BOOL::default();
        let result = unsafe { platform.controller().IsVisible(&mut value) }
            .map(|_| value.as_bool())
            .map_err(|e| e.to_string());
        let _ = tx.send(result);
    })
    .map_err(|e| e.to_string())?;
    rx.recv_timeout(Duration::from_secs(4))
        .map_err(|e| e.to_string())?
}
fn wait_until(mut condition: impl FnMut() -> bool) -> bool {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if condition() {
            return true;
        }
        if std::time::Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
}
/// What Zeph draws on WhatsApp's page: the notes after an update and the blur panel.
#[cfg(windows)]
fn on_the_page(app: &AppHandle, a: &str, b: &str) -> Result<Vec<Value>, String> {
    crate::sessions::close_panel(app);
    let is = |label: &str, script: &str| eval(app, label, script).ok().as_deref() == Some("true");
    let lead = || crate::sessions::on_screen(app).map(|v| v.label().to_string());
    if !wait_until(|| lead().is_some()) {
        return Err("no account on screen".into());
    }
    let lead = lead().ok_or("no account on screen")?;
    let other = if lead == a { b } else { a };
    let text = "(e=>{const c=getComputedStyle(e);return [c.fontFamily.split(',')[0],c.fontSize]})";

    // With the account bar, whose settings also say "nothing of Zeph on the page".
    let mut settings = crate::settings::load(app);
    settings.nav_style = "top".into();
    crate::settings::save(app, &settings).map_err(|e| e.to_string())?;
    let notes = "document.querySelector('[data-zeph=whats-new]')";
    // The page is signed out: stand in for the chat list the notes wait for.
    eval(app, &lead, "document.getElementById('pane-side')||document.body.appendChild(Object.assign(document.createElement('div'),{id:'pane-side'}));true")?;
    crate::whatsnew::announce(app);
    let start = std::time::Instant::now();
    let open = wait_until(|| {
        is(
            &lead,
            &format!("!!{notes}?.shadowRoot.querySelector('dialog').open"),
        )
    });
    let open_ms = start.elapsed().as_millis();
    let look = eval(
        app,
        &lead,
        &format!("{text}({notes}.shadowRoot.querySelector('h2'))"),
    )?;
    let read = format!("{notes}.shadowRoot.querySelector('button').click();!{notes}");
    let closed = is(&lead, &read);
    eval(
        app,
        &lead,
        "document.getElementById('pane-side')?.remove();true",
    )?;
    // It stays closed, and Settings never came up for it.
    std::thread::sleep(Duration::from_millis(1500));
    let stays = is(&lead, &format!("!{notes}")) && !visible(app, "settings").unwrap_or(false);
    let whats_new = json!({"test":"whats_new_opens_over_whatsapp_once","pass":open&&closed&&stays&&!look.contains("Times"),"open":open,"open_ms":open_ms,"closed":closed,"stays":stays,"look":look});

    // The chat list's edge, moved with the keyboard: saved, and the other account follows.
    let list = "(()=>{const e=document.createElement('div');e.id='smoke-list';e.style='position:fixed;inset:0;display:flex';e.innerHTML='<div style=\"flex:0 0 30%;display:flex;flex-direction:column;padding-right:2px\"><header style=\"height:80px\">x</header><div style=\"flex:1\"><div id=side style=\"height:100%\">x</div></div></div><div style=\"flex:1\"></div>';document.body.append(e);return true})()";
    let grip = "document.querySelector('#smoke-list [data-zeph-grip]')";
    eval(app, &lead, list)?;
    eval(app, other, list)?;
    let grips = wait_until(|| is(&lead, &format!("!!{grip}")) && is(other, &format!("!!{grip}")));
    eval(
        app,
        &lead,
        &format!("{grip}?.dispatchEvent(new KeyboardEvent('keydown',{{key:'Home'}}));true"),
    )?;
    let narrow = "Math.round(document.querySelector('[data-zeph-list]').getBoundingClientRect().width)===265&&document.querySelector('[data-zeph-list]>header')!==null&&document.getElementById('side').offsetHeight>innerHeight/2";
    let saved = wait_until(|| crate::settings::load(app).chat_list_width == 265);
    let both = wait_until(|| is(&lead, narrow) && is(other, narrow));
    for label in [&*lead, other] {
        eval(
            app,
            label,
            "document.getElementById('smoke-list')?.remove();true",
        )?;
    }
    let chat_list = json!({"test":"chat_list_width_is_saved_for_every_account","pass":grips&&saved&&both,"grips":grips,"saved":saved,"both":both});

    // One account blurred, the other not: the switch leaves both the same.
    let set =
        |label: &str, on: bool| eval(app, label, &format!("window.__zephPrivacy.set({on});true"));
    let blurred = |label: &str| {
        is(
            label,
            "document.documentElement.getAttribute('data-wr-privacy')==='on'",
        )
    };
    set(&lead, false)?;
    set(other, true)?;
    crate::window::toggle_privacy_blur(app);
    let both_on = wait_until(|| blurred(&lead)) && blurred(other);
    crate::window::toggle_privacy_blur(app);
    let both_off = wait_until(|| !blurred(&lead) && !blurred(other));
    let toggle = json!({"test":"blur_switch_keeps_accounts_the_same","pass":both_on&&both_off,"both_on":both_on,"both_off":both_off});

    crate::sessions::open_panel(app, Some("main")).map_err(|e| e.to_string())?;
    // By its button: that also takes the page's permission to call the command.
    eval(
        app,
        "settings",
        "document.getElementById('choose_blur').click();true",
    )?;
    let panel = "document.querySelector('[data-zeph=privacy]').shadowRoot.querySelector('.panel')";
    let shown = wait_until(|| is(&lead, &format!("!{panel}.hidden")));
    let look = eval(app, &lead, &format!("{text}({panel}.querySelector('.l')).concat(getComputedStyle({panel}).backgroundColor,getComputedStyle(document.documentElement).getPropertyValue('--zeph-card'))"))?;
    let fits = is(&lead, &format!("(r=>r.top>=0&&r.left>=0&&r.right<=innerWidth&&r.bottom<=innerHeight)({panel}.getBoundingClientRect())"));
    let settings_gone = wait_until(|| !visible(app, "settings").unwrap_or(true));
    let escaped = is(&lead, &format!("window.dispatchEvent(new KeyboardEvent('keydown',{{key:'Escape',cancelable:true}}))===false&&{panel}.hidden"));
    let blur = json!({"test":"blur_panel_opens_from_settings_in_zeph_look","pass":shown&&fits&&settings_gone&&escaped&&!look.contains("Times")&&look.contains("14px"),"shown":shown,"fits":fits,"settings_gone":settings_gone,"escaped":escaped,"look":look});
    // "/" in an empty message, letters to narrow the list, Enter: the text is in the box.
    let mut settings = crate::settings::load(app);
    settings.quick_replies = vec![
        crate::settings::QuickReply {
            title: "Address".into(),
            text: "Main street 1".into(),
        },
        crate::settings::QuickReply {
            title: "Price".into(),
            text: "It is 10.\nThanks!".into(),
        },
    ];
    crate::settings::save(app, &settings).map_err(|e| e.to_string())?;
    let list = "document.querySelector('[data-zeph=quick-replies]')";
    eval(app, &lead, "document.body.insertAdjacentHTML('beforeend','<div id=main><footer style=\"position:fixed;bottom:0;width:600px;height:50px\"><div id=smoke-box contenteditable=true></div></footer></div>');window.__key=(e,key)=>e.dispatchEvent(new KeyboardEvent('keydown',{key,bubbles:true,composed:true,cancelable:true}));true")?;
    let opened = wait_until(|| {
        is(&lead, &format!("(b=>{{b.focus();b.dispatchEvent(new FocusEvent('focusin',{{bubbles:true}}));{list}||__key(b,'/');return !!{list}}})(document.getElementById('smoke-box'))"))
    });
    let picked = is(&lead, &format!("(i=>{{i.value='pri';i.dispatchEvent(new Event('input'));const one={list}.shadowRoot.querySelectorAll('li').length===1;__key(i,'Enter');return one&&!{list}}})({list}.shadowRoot.querySelector('input'))"));
    let text = eval(
        app,
        &lead,
        "document.getElementById('smoke-box').innerText.trim()",
    )?;
    eval(app, &lead, "document.getElementById('main').remove();true")?;
    let replies = json!({"test":"quick_reply_fills_the_message_box","pass":opened&&picked&&text.contains("It is 10.")&&text.contains("Thanks!"),"opened":opened,"picked":picked,"text":text});
    Ok(vec![chat_list, whats_new, toggle, blur, replies])
}
/// The second account dragged in front of the first, in the tabs of the account bar,
/// twice.
#[cfg(windows)]
fn drag_tab(app: &AppHandle) -> Result<Value, String> {
    let order = || {
        let mut list = crate::accounts::load(app).accounts;
        list.sort_by_key(|a| a.order);
        list.into_iter().map(|a| a.id).collect::<Vec<_>>()
    };
    let shows = |ids: &[String]| {
        eval(
            app,
            "shell-main",
            "[...document.querySelectorAll('.tab-btn')].map(b=>b.dataset.id).join()",
        )
        .ok()
            == Some(format!("{:?}", ids.join(",")))
    };
    let before = order();
    let ready = wait_until(|| shows(&before));
    let mut after = before.clone();
    after.swap(0, 1);
    let (mut saved, mut drawn) = (true, true);
    // And back: the test's accounts outlive a run.
    for want in [&after, &before] {
        eval(
            app,
            "shell-main",
            "(()=>{const b=document.querySelectorAll('.tab-btn')[1],r=b.getBoundingClientRect(),y=r.y+9,x=r.x+r.width/2,go=(t,x)=>b.dispatchEvent(new PointerEvent(t,{bubbles:true,clientX:x,clientY:y,pointerType:'mouse'}));go('pointerdown',x);go('pointermove',x-20);go('pointermove',x-600);go('pointerup',x-600);return true})()",
        )?;
        saved &= wait_until(|| order() == *want);
        drawn &= wait_until(|| shows(want));
    }
    Ok(
        json!({"test":"dragging_a_tab_saves_the_account_order","pass":ready&&saved&&drawn,"ready":ready,"saved":saved,"drawn":drawn}),
    )
}
/// An AI service on this computer, set up in Settings and used on a message: every
/// step through the buttons, so also through the pages' permissions.
#[cfg(windows)]
fn translation(app: &AppHandle, page: &str) -> Result<Value, String> {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let url = format!(
        "http://{}/v1",
        listener.local_addr().map_err(|e| e.to_string())?
    );
    let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = sent.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let (mut request, mut part) = (Vec::new(), [0; 4096]);
            while !request.ends_with(b"]}") && !request.ends_with(b"\"}") {
                match stream.read(&mut part) {
                    Ok(n) if n > 0 => request.extend_from_slice(&part[..n]),
                    _ => break,
                }
            }
            log.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&request).into_owned());
            let body = r#"{"choices":[{"message":{"content":"Halo dunia"}}]}"#;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let is = |label: &str, script: &str| eval(app, label, script).is_ok_and(|v| v == "true");
    let button = "document.querySelector('[data-zeph=translate]')";
    let message = "document.getElementById('smoke-message')";
    let point = format!("{message}.dispatchEvent(new MouseEvent('mouseover',{{bubbles:true}}))");
    eval(app, page, "document.body.insertAdjacentHTML('beforeend','<div id=main><div class=message-in><div data-pre-plain-text=x class=copyable-text><span id=smoke-message class=selectable-text>Hello world</span></div></div></div>');true")?;
    eval(app, page, &format!("{point};true"))?;
    std::thread::sleep(Duration::from_millis(500));
    let off = is(page, &format!("!{button}"));

    crate::sessions::open_panel(app, Some("main")).map_err(|e| e.to_string())?;
    let ready = wait_until(|| {
        is(
            "settings",
            "document.getElementById('ai_language').options.length>1",
        )
    });
    eval(app, "settings", &format!("(f=>{{f('enabled').click();f('service').value='';f('service').dispatchEvent(new Event('change'));f('url').value='{url}';f('model').value='m';f('save').click()}})(n=>document.getElementById('ai_'+n));true"))?;
    let set_up = wait_until(|| {
        is(
            "settings",
            "document.getElementById('ai_note').textContent.includes('Halo dunia')",
        )
    });
    eval(
        app,
        "settings",
        "document.getElementById('back-to-chat').click();true",
    )?;
    let back = wait_until(|| !visible(app, "settings").unwrap_or(true));

    // The page asks again at most every five seconds.
    std::thread::sleep(Duration::from_secs(5));
    let offered = wait_until(|| is(page, &format!("({point},!!{button}&&!{button}.hidden)")));
    let only_the_test = sent.lock().unwrap().len() == 1;
    eval(
        app,
        page,
        &format!("{button}.shadowRoot.querySelector('button').click();true"),
    )?;
    let shown = wait_until(|| {
        is(
            page,
            "document.querySelector('#main [data-zeph=translation]')?.textContent==='Halo dunia'",
        )
    });
    let right_text = sent
        .lock()
        .unwrap()
        .last()
        .is_some_and(|r| r.contains("Hello world"));
    eval(
        app,
        page,
        &format!("{point};{button}.shadowRoot.querySelectorAll('button')[1].click();true"),
    )?;
    let panel = "document.querySelector('[data-zeph=summary]')";
    let summary = wait_until(|| {
        is(page, &format!("(t=>!!t&&!t.hidden&&t.textContent==='Halo dunia')({panel}?.shadowRoot.querySelector('.text'))"))
    });
    // The text being written gives way to its translation, and stays in the box.
    eval(app, page, &format!("{panel}.shadowRoot.querySelector('.close').click();document.getElementById('main').insertAdjacentHTML('beforeend','<footer><div id=smoke-draft contenteditable=true>Good night</div></footer>');document.getElementById('smoke-draft').focus();true"))?;
    let typed = "document.querySelector('[data-zeph=typed]')";
    let draft_offered = wait_until(|| is(page, &format!("!!{typed}&&!{typed}.hidden")));
    if draft_offered {
        eval(
            app,
            page,
            &format!("{typed}.shadowRoot.querySelector('button').click();true"),
        )?;
    }
    let draft = wait_until(|| {
        is(
            page,
            "document.getElementById('smoke-draft').textContent==='Halo dunia'",
        )
    }) && sent
        .lock()
        .unwrap()
        .last()
        .is_some_and(|r| r.contains("Good night"));
    eval(app, page, "document.getElementById('main').remove();true")?;
    Ok(
        json!({"test":"a_message_is_translated_once_a_service_is_set_up","pass":off&&ready&&set_up&&back&&offered&&only_the_test&&shown&&right_text&&summary&&draft,"draft_offered":draft_offered,"draft":draft,"off":off,"ready":ready,"set_up":set_up,"back":back,"offered":offered,"only_the_test":only_the_test,"shown":shown,"right_text":right_text,"summary":summary}),
    )
}

/// The mode menu of the account bar: opened from its button, each way to close it.
#[cfg(windows)]
fn mode_menu(app: &AppHandle) -> Result<Value, String> {
    use crate::mode_menu::LABEL;
    let button = "[...document.querySelectorAll('.mode-btn')].find(b=>b.getClientRects().length)";
    // Ready for a person: visible, and with the keyboard focus on its page.
    let shown = || {
        app.get_window(LABEL)
            .is_some_and(|w| w.is_visible().unwrap_or(false))
            && eval(app, LABEL, "document.hasFocus()").ok().as_deref() == Some("true")
    };
    let gone = || wait_until(|| app.get_window(LABEL).is_none());
    let open = || -> Result<u128, String> {
        // Longer than the pause that keeps one click from closing and reopening it.
        std::thread::sleep(Duration::from_millis(400));
        let start = std::time::Instant::now();
        eval(app, "shell-main", &format!("{button}.click();true"))?;
        if wait_until(shown) {
            Ok(start.elapsed().as_millis())
        } else {
            Err(format!(
                "the mode menu did not open: {:?} {:?}",
                eval(app, "shell-main", &format!("({button}||{{}}).id+' '+document.documentElement.dataset.mode")),
                eval(app, LABEL, "document.readyState+' '+typeof ZephModes+' '+document.body.innerText.slice(0,60)+' '+location.href")
            ))
        }
    };
    let press = |key: &str| {
        let script = format!("document.dispatchEvent(new KeyboardEvent('keydown',{{key:'{key}',bubbles:true,cancelable:true}}));document.activeElement.dataset.mode||''");
        eval(app, LABEL, &script)
    };
    let mode = || crate::accounts::load(app).mode;
    // The synthetic accounts outlive a run, so say here which of them are for work.
    let set_work = |on: bool| {
        let mut f = crate::accounts::load(app);
        f.accounts.iter_mut().for_each(|a| a.work = on);
        crate::accounts::save(app, &f).map_err(|e| e.to_string())
    };
    set_work(true)?;
    let first = open()?;
    let (menu, main) = (
        app.get_window(LABEL).ok_or("missing menu")?,
        app.get_window("main").ok_or("missing main")?,
    );
    let (at, size) = (
        menu.outer_position().map_err(|e| e.to_string())?,
        menu.inner_size().map_err(|e| e.to_string())?,
    );
    let (from, room) = (
        main.inner_position().map_err(|e| e.to_string())?,
        main.inner_size().map_err(|e| e.to_string())?,
    );
    let inside = at.x >= from.x
        && at.y > from.y
        && at.x + size.width as i32 <= from.x + room.width as i32
        && at.y + size.height as i32 <= from.y + room.height as i32;
    let page = eval(app, LABEL, "JSON.stringify({plain:!document.querySelector('.action'),fits:document.documentElement.scrollHeight<=innerHeight+1&&innerHeight-document.getElementById('menu').offsetHeight<3,modes:document.querySelectorAll('[role=menuitemradio]').length,checked:document.querySelector('[aria-checked=true]').dataset.mode,focus:document.hasFocus()&&document.activeElement.dataset.mode})")?;
    let expanded = wait_until(|| {
        eval(
            app,
            "shell-main",
            &format!("{button}.getAttribute('aria-expanded')"),
        )
        .ok()
        .as_deref()
            == Some("\"true\"")
    });
    // The arrows move, Enter is the button's own click.
    let moved = press("ArrowDown")?;
    eval(app, LABEL, "document.activeElement.click();true")?;
    let chosen = gone() && wait_until(|| mode() == crate::accounts::Mode::Focus);
    let second = open()?;
    press("Escape")?;
    let escaped = gone() && mode() == crate::accounts::Mode::Focus;
    let collapsed = wait_until(|| {
        eval(
            app,
            "shell-main",
            &format!("{button}.hasAttribute('aria-expanded')"),
        )
        .ok()
        .as_deref()
            == Some("false")
    });
    open()?;
    // What a click on the main window does. set_focus() asks for the foreground,
    // and the hidden desktop these checks run on often ignores that.
    let hwnd = main.hwnd().map_err(|e| e.to_string())?.0 as isize;
    app.run_on_main_thread(move || {
        use windows::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::SetActiveWindow};
        // SAFETY: a window of this thread; a stale handle only makes the call fail.
        let _ = unsafe { SetActiveWindow(HWND(hwnd as _)) };
    })
    .map_err(|e| e.to_string())?;
    let left = gone();
    open()?;
    eval(app, "shell-main", &format!("{button}.click();true"))?;
    let toggled = gone();
    // Without a work account the menu offers to choose them.
    set_work(false)?;
    open()?;
    eval(app, LABEL, "document.querySelector('.action').click();true")?;
    let settings = [
        gone(),
        wait_until(|| visible(app, "settings").unwrap_or(false)),
    ];
    crate::sessions::close_panel(app);
    crate::window::apply_mode(app, crate::accounts::Mode::Normal)?;
    Ok(
        json!({"test":"mode_menu_opens_from_its_button_and_closes","pass":inside&&page.contains("\\\"plain\\\":true,\\\"fits\\\":true")&&page.contains("\\\"modes\\\":4")&&expanded&&moved=="\"focus\""&&chosen&&escaped&&collapsed&&left&&toggled&&settings==[true,true],"inside":inside,"at":[at.x-from.x,at.y-from.y,size.width,size.height],"page":page,"expanded":expanded,"moved":moved,"chosen":chosen,"escaped":escaped,"collapsed":collapsed,"left":left,"toggled":toggled,"settings":settings,"open_ms":[first as u64,second as u64]}),
    )
}
/// ZEPH_SMOKE_EXTENSION is the folder of an extension to run the test with, such
/// as scripts/smoke-extension, which asks for every page and marks what it gets.
fn has_probe(app: &AppHandle, label: &str) -> bool {
    let mark = "document.documentElement.dataset.zephProbe==='1'";
    eval(app, label, mark).is_ok_and(|v| v == "true")
}
fn extension_slot(app: &AppHandle) -> Result<Option<String>, String> {
    let panel = app.get_webview("settings").ok_or("missing local panel")?;
    let view = crate::extensions::extensions_overview(panel, app.clone())?;
    let view = serde_json::to_value(view).map_err(|e| e.to_string())?;
    Ok(view["items"][0]["slot"].as_str().map(str::to_string))
}
/// An extension runs on every account and on none of Zeph's own pages. Without one
/// the same checks show that nothing is loaded, also after a run that had it.
fn extensions(app: &AppHandle, accounts: [&str; 2]) -> Result<Vec<Value>, String> {
    let dir = std::env::var_os("ZEPH_SMOKE_EXTENSION").map(std::path::PathBuf::from);
    let probe = dir.as_ref().is_some_and(|d| d.ends_with("smoke-extension"));
    let panel = app.get_webview("settings").ok_or("missing local panel")?;
    let on_accounts = wait_until(|| accounts.iter().all(|a| has_probe(app, a) == probe));
    let on_ours = ["settings", "shell-main"].map(|l| has_probe(app, l));
    let view = crate::extensions::extensions_overview(panel.clone(), app.clone())?;
    let view = serde_json::to_value(view).map_err(|e| e.to_string())?;
    let listed = match &dir {
        Some(_) => view["enabled"] == true && view["items"][0]["state"] == "on",
        None => view["enabled"] == false,
    };
    let mut checks = vec![
        json!({"test":"extension_only_on_accounts","pass":on_accounts&&on_ours==[false,false]}),
        json!({"test":"extension_list_matches_what_runs","pass":listed&&view["restart"]==false,"view":view}),
    ];
    let shown = "!document.getElementById('top-extensions').hidden";
    let shown = eval(app, "shell-main", shown)? == "true";
    checks.push(json!({"test":"extensions_button_only_when_on","pass":shown==dir.is_some()}));
    if probe {
        checks.push(extensions_menu(app)?);
    }
    if let (true, Some(slot)) = (probe, extension_slot(app)?) {
        let label = crate::extensions::OPTIONS_LABEL;
        // Twice: the second one takes the place of the first.
        for _ in 0..2 {
            let open = crate::extensions::open_extension_options;
            tauri::async_runtime::block_on(open(panel.clone(), app.clone(), slot.clone()))?;
        }
        let title = "document.title==='Zeph smoke probe'&&location.protocol==='chrome-extension:'";
        let opened = wait_until(|| eval(app, label, title).is_ok_and(|v| v == "true"));
        eval(app, label, "window.__denied=0;(window.__TAURI__?window.__TAURI__.core.invoke('get_settings'):Promise.reject()).then(()=>window.__denied=1,()=>window.__denied=2);true")?;
        let denied =
            wait_until(|| eval(app, label, "window.__denied===2").is_ok_and(|v| v == "true"));
        checks.push(json!({"test":"extension_options_open_without_app_access","pass":opened&&denied,"opened":opened,"denied":denied}));
        crate::extensions::close_options(app);
    }
    Ok(checks)
}

/// The menu of the bar's extensions button, also straight from the mode's menu.
fn extensions_menu(app: &AppHandle) -> Result<Value, String> {
    use crate::{extensions::OPTIONS_LABEL, mode_menu::LABEL};
    let press = |id: &str| {
        let click = format!("document.getElementById('{id}').click();true");
        eval(app, "shell-main", &click)
    };
    let shows = |what: &str| wait_until(|| eval(app, LABEL, what).is_ok_and(|v| v == "true"));
    press("top-mode")?;
    let mode = shows("document.querySelectorAll('[role=menuitemradio]').length===4");
    press("top-extensions")?;
    let listed = shows("(()=>{const b=document.querySelector('#extensions button');return !!b&&b.innerText.includes('Zeph smoke probe')&&!b.ariaDisabled&&document.querySelectorAll('button').length===2})()");
    let visible = wait_until(|| {
        let menu = app.get_window(LABEL);
        menu.is_some_and(|w| w.is_visible().unwrap_or(false))
    });
    if listed {
        eval(
            app,
            LABEL,
            "document.querySelector('#extensions button').click();true",
        )?;
    }
    let title = "document.title==='Zeph smoke probe'&&location.protocol==='chrome-extension:'";
    let opened = wait_until(|| eval(app, OPTIONS_LABEL, title).is_ok_and(|v| v == "true"));
    let gone = wait_until(|| app.get_window(LABEL).is_none());
    crate::extensions::close_options(app);
    Ok(
        json!({"test":"extensions_menu_opens_its_page","pass":mode&&listed&&visible&&opened&&gone,"mode":mode,"listed":listed,"visible":visible,"opened":opened,"gone":gone}),
    )
}

/// The tray's menu, from the click's point on. The click itself is the system's.
fn tray_menu(app: &AppHandle) -> Result<Value, String> {
    use crate::mode_menu::LABEL;
    let gone = || wait_until(|| app.get_window(LABEL).is_none());
    let screen = app
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or("no screen")?;
    let area = *screen.work_area();
    let corner = (
        area.position.x + area.size.width as i32 - 40,
        area.position.y + area.size.height as i32 + 10,
    );
    let open = || -> Result<u128, String> {
        let start = std::time::Instant::now();
        crate::mode_menu::open_tray(app, corner);
        let shown = wait_until(|| {
            app.get_window(LABEL)
                .is_some_and(|w| w.is_visible().unwrap_or(false))
        });
        shown
            .then(|| start.elapsed().as_millis())
            .ok_or("the tray menu did not open".into())
    };
    let press = |id: &str| {
        eval(
            app,
            LABEL,
            &format!("document.querySelector({id:?}).click();true"),
        )
    };
    let first = open()?;
    let menu = app.get_window(LABEL).ok_or("missing menu")?;
    let (at, size) = (
        menu.inner_position().map_err(|e| e.to_string())?,
        menu.inner_size().map_err(|e| e.to_string())?,
    );
    let on_screen = at.x >= area.position.x
        && at.y >= area.position.y
        && at.x + size.width as i32 <= area.position.x + area.size.width as i32
        && at.y + size.height as i32 <= area.position.y + area.size.height as i32;
    let page = eval(app, LABEL, "[document.querySelectorAll('#accounts button').length,document.querySelectorAll('#modes button').length,document.querySelectorAll('[aria-checked=true]').length,document.documentElement.scrollHeight<=innerHeight+1&&innerHeight-document.getElementById('menu').offsetHeight<3].join()")?;
    press("#modes button:nth-child(2)")?;
    let chosen =
        gone() && wait_until(|| crate::accounts::load(app).mode == crate::accounts::Mode::Focus);
    crate::window::apply_mode(app, crate::accounts::Mode::Normal)?;
    // A second click while it is open moves it, as with the system's menu.
    open()?;
    crate::mode_menu::open_tray(app, corner);
    std::thread::sleep(Duration::from_millis(900));
    let again = app
        .get_window(LABEL)
        .is_some_and(|w| w.is_visible().unwrap_or(false));
    eval(app, LABEL, "document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true}));true")?;
    let escaped = gone();
    Ok(
        json!({"test":"tray_menu_opens_acts_and_closes","pass":on_screen&&page=="\"2,4,1,true\""&&chosen&&again&&escaped,"on_screen":on_screen,"at":[at.x,at.y,size.width,size.height],"area":[area.position.x,area.position.y,area.size.width,area.size.height],"page":page,"chosen":chosen,"again":again,"escaped":escaped,"ms":first as u64}),
    )
}
fn fills_client(app: &AppHandle, label: &str) -> bool {
    let handle = app.clone();
    let label = label.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = app.run_on_main_thread(move || {
        let result = (|| {
            let w = handle.get_window("main")?;
            let scale = w.scale_factor().ok()?;
            let client = w.inner_size().ok()?;
            let bounds = handle.get_webview(&label)?.bounds().ok()?;
            let origin = bounds.position.to_physical::<i32>(scale);
            let size = bounds.size.to_physical::<u32>(scale);
            Some(size.width == client.width && origin.y as u32 + size.height == client.height)
        })();
        let _ = tx.send(result == Some(true));
    });
    rx.recv_timeout(Duration::from_secs(3)).unwrap_or(false)
}
pub fn start(app: &AppHandle) {
    // An earlier run left its AI service set up; the pages must not see that.
    if let Ok(dir) = app.path().app_config_dir() {
        let _ = std::fs::remove_file(dir.join("ai.json"));
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(8));
        let mut result: Vec<Value> = vec![];
        let run = (|| -> Result<(), String> {
            let f = crate::accounts::load(&app);
            let a = &f.accounts[0];
            let b = &f.accounts[1];
            let label = crate::accounts::window_label(&a.id);
            let startup_hidden = crate::settings::start_hidden(
                crate::settings::load(&app).start_minimized,
                &std::env::args().collect::<Vec<_>>(),
            );
            result.push(json!({"test":"startup_visibility_matches_explicit_foreground_request","pass":app.get_window("main").unwrap().is_visible().unwrap_or(false)!=startup_hidden}));
            // Reproduce the installed-app regression: the page reports no
            // anchor while loading/QR login, then mounts/unmounts its header.
            crate::sessions::activate(&app, &label);
            let login_script = "!!document.body && !document.getElementById('pane-side') && (/QR|scan|código|vincular|link devices|phone number|número de telefone|WhatsApp on your|WhatsApp no seu/i.test(document.body.innerText))";
            let mut login_ready = false;
            for _ in 0..40 {
                if eval(&app, &label, login_script)? == "true" {
                    login_ready = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(300));
            }
            crate::dlog::log("smoke: real_whatsapp_login_screen_without_linked_account");
            result.push(json!({"test":"real_whatsapp_login_screen_without_linked_account","pass":login_ready}));
            for (step, mounted) in [false, true, false, true, false].into_iter().enumerate() {
                eval(&app, &label, &format!("window.__menuStep=-1;window.__TAURI__.core.invoke('report_integration',{{mounted:{mounted},detector:false,loaded:true}}).then(()=>window.__menuStep={step})"))?;
                for _ in 0..20 {
                    if eval(&app, &label, &format!("window.__menuStep==={step}"))? == "true" {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                if eval(&app, &label, &format!("window.__menuStep==={step}"))? != "true" {
                    return Err("menu transition stalled".into());
                }
                let w = app.get_window("main").unwrap();
                let client = w.inner_size().map_err(|e| e.to_string())?;
                let bounds = app
                    .get_webview(&label)
                    .unwrap()
                    .bounds()
                    .map_err(|e| e.to_string())?;
                let scale = w.scale_factor().unwrap_or(1.);
                let origin = bounds.position.to_physical::<i32>(scale);
                let size = bounds.size.to_physical::<u32>(scale);
                if origin.y as u32 + size.height != client.height || size.width != client.width {
                    return Err(format!("webview bounds mismatch step={step} mounted={mounted} scale={scale} client={client:?} origin={origin:?} size={size:?}"));
                }
            }
            // The other accounts are built once the first chat list is ready, which
            // the transitions above reported.
            let live = wait_until(|| {
                app.get_webview(&label).is_some()
                    && app
                        .get_webview(&crate::accounts::window_label(&b.id))
                        .is_some()
            });
            crate::dlog::log("smoke: two_live_profiles");
            result.push(json!({"test":"two_live_profiles","pass":live}));
            crate::dlog::log("smoke: login_header_transitions_do_not_deadlock");
            result.push(json!({"test":"login_header_transitions_do_not_deadlock","pass":true}));
            crate::dlog::log("smoke: physical_bounds_have_no_bottom_gap");
            result.push(json!({"test":"physical_bounds_have_no_bottom_gap","pass":true}));
            // These profiles are isolated from the user's sessions. A logged-out
            // WhatsApp view must still allow opening the local account panel.
            crate::dlog::log("smoke: logged_out_profile_has_management_access");
            result.push(json!({"test":"logged_out_profile_has_management_access","pass":app.get_webview("shell-main").is_some()&&crate::accounts::startup_account(&f).is_some()}));
            eval(&app, &label, "window.__zephSmokeToken='same-live-view'")?;
            crate::sessions::detach(&app, &a.id)?;
            crate::dlog::log("smoke: detach_without_recreate");
            result.push(json!({"test":"detach_without_recreate","pass":app.get_webview(&label).unwrap().window().label().starts_with("detached-")&&eval(&app,&label,"window.__zephSmokeToken==='same-live-view'")?=="true"}));
            crate::sessions::attach(&app, &a.id)?;
            crate::dlog::log("smoke: reattach_preserves_view");
            result.push(json!({"test":"reattach_preserves_view","pass":app.get_webview(&label).unwrap().window().label()=="main"&&eval(&app,&label,"window.__zephSmokeToken==='same-live-view'")?=="true"}));
            #[cfg(windows)]
            for (test, method) in [
                ("a_crashed_browser_is_started_again", "Browser.crash"),
                ("a_crashed_page_is_loaded_again", "Page.crash"),
            ] {
                eval(&app, &label, "window.__zephSmokeToken='before-the-crash'")?;
                app.get_webview(&label)
                    .ok_or("missing view")?
                    .with_webview(move |v| {
                        let done = webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(
                            Box::new(|_, _| Ok(())),
                        );
                        let method = windows::core::HSTRING::from(method);
                        // SAFETY: the UI thread that owns the view.
                        unsafe {
                            if let Ok(core) = v.controller().CoreWebView2() {
                                let _ = core.CallDevToolsProtocolMethod(
                                    &method,
                                    windows::core::w!("{}"),
                                    &done,
                                );
                            }
                        }
                    })
                    .map_err(|e| e.to_string())?;
                let back = (0..4).any(|_| wait_until(|| {
                    eval(&app, &label, "location.host==='web.whatsapp.com'&&!window.__zephSmokeToken&&document.readyState==='complete'")
                        .is_ok_and(|v| v == "true")
                }));
                let shown = visible(&app, &label).unwrap_or(false) && fills_client(&app, &label);
                crate::dlog::log(&format!("smoke: {test}"));
                result.push(json!({"test":test,"pass":back&&shown,"back":back,"shown":shown}));
            }
            let second_label = crate::accounts::window_label(&b.id);
            crate::sessions::activate(&app, &label);
            eval(
                &app,
                &second_label,
                "window.__zephCloseSmokeToken='preserve-close-view'",
            )?;
            crate::sessions::detach(&app, &b.id)?;
            app.get_window(&format!("detached-{}", b.id))
                .ok_or("missing detached window")?
                .close()
                .map_err(|e| e.to_string())?;
            let returned_to_main_without_stealing_selection = wait_until(|| {
                crate::sessions::selected(&app, "main").as_deref() == Some(label.as_str())
                    && app
                        .get_webview(&second_label)
                        .is_some_and(|view| view.window().label() == "main")
                    && visible(&app, &label).unwrap_or(false)
                    && !visible(&app, &second_label).unwrap_or(true)
            });
            result.push(json!({"test":"closing_detached_window_preserves_main_account","pass":returned_to_main_without_stealing_selection&&eval(&app,&second_label,"window.__zephCloseSmokeToken==='preserve-close-view'")?=="true"}));
            for cycle in 0..12 {
                crate::sessions::schedule_layout(&app, "main");
                crate::sessions::detach(&app, &b.id)?;
                crate::sessions::schedule_layout(&app, &format!("detached-{}", b.id));
                crate::sessions::attach(&app, &b.id)?;
                let target = crate::accounts::window_label(&b.id);
                if eval(&app, &target, "2+2")? != "4" {
                    return Err(format!("reparent/layout circular wait at cycle {cycle}"));
                }
            }
            result.push(json!({"test":"reparent_with_pending_layout_12_cycles","pass":true}));
            crate::sessions::activate(&app, &label);
            crate::sessions::open_panel(&app, Some("main")).map_err(|e| e.to_string())?;
            std::thread::sleep(Duration::from_secs(2));
            crate::dlog::log("smoke: local_panel_same_window");
            result.push(json!({"test":"local_panel_same_window","pass":app.get_webview("settings").is_some_and(|v|v.window().label()=="main"&&crate::integration::trusted_local(&v))}));
            crate::dlog::log("smoke: local_panel_loaded");
            result.push(json!({"test":"local_panel_loaded","pass":eval(&app,"settings","document.querySelectorAll('.group').length>=7")?=="true"}));
            result.extend(extensions(&app, [&label, &second_label])?);
            crate::sessions::close_panel(&app);
            crate::sessions::activate(&app, &label);
            eval(&app,&label,"window.__smokeDenied=null;window.__TAURI__.core.invoke('get_settings').then(()=>window.__smokeDenied=false,()=>window.__smokeDenied=true)")?;
            for _ in 0..20 {
                if eval(&app, &label, "window.__smokeDenied===true")? == "true" {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            crate::dlog::log("smoke: remote_cannot_read_settings");
            result.push(json!({"test":"remote_cannot_read_settings","pass":eval(&app,&label,"window.__smokeDenied===true")?=="true"}));
            crate::sessions::close_panel(&app);
            app.get_window("main")
                .unwrap()
                .set_size(tauri::LogicalSize::new(900., 650.))
                .map_err(|e| e.to_string())?;
            result.push(
                json!({"test":"native_resize","pass":wait_until(||fills_client(&app,&label))}),
            );
            let w = app.get_window("main").unwrap();
            for (width, height) in [(560., 480.), (1100., 800.), (900., 650.)] {
                w.set_size(tauri::LogicalSize::new(width, height))
                    .map_err(|e| e.to_string())?;
                if !wait_until(|| fills_client(&app, &label)) {
                    return Err("resize did not fill client area".into());
                }
            }
            crate::dlog::log("smoke: repeated_resize_fills_client_area");
            result.push(json!({"test":"repeated_resize_fills_client_area","pass":true}));
            w.maximize().map_err(|e| e.to_string())?;
            crate::dlog::log("smoke: maximized_view_has_no_client_gap");
            result.push(json!({"test":"maximized_view_has_no_client_gap","pass":wait_until(||fills_client(&app,&label))}));
            w.unmaximize().map_err(|e| e.to_string())?;
            // Concurrent callers must finish on exactly one authoritative view.
            for _ in 0..6 {
                let h1 = app.clone();
                let l1 = label.clone();
                let h2 = app.clone();
                let l2 = crate::accounts::window_label(&f.accounts[1].id);
                let first = std::thread::spawn(move || crate::sessions::activate(&h1, &l1));
                let second = std::thread::spawn(move || crate::sessions::activate(&h2, &l2));
                first.join().map_err(|_| "activation worker failed")?;
                second.join().map_err(|_| "activation worker failed")?;
            }
            crate::sessions::activate(&app, &label);
            eval(&app, &label, "true")?; // UI queue barrier after the final request.
            let global_active = app
                .state::<crate::accounts::ActiveAccount>()
                .lock()
                .unwrap()
                .clone();
            crate::dlog::log("smoke: rapid_account_switch_identity_consistent");
            result.push(json!({"test":"rapid_account_switch_identity_consistent","pass":crate::sessions::selected(&app,"main").as_deref()==Some(label.as_str())&&global_active==label&&app.get_window("main").unwrap().title().map_err(|e|e.to_string())?.ends_with(&a.name)}));
            crate::dlog::log("smoke: rapid_account_switch_exactly_one_visible");
            result.push(json!({"test":"rapid_account_switch_exactly_one_visible","pass":visible(&app,&label)?&&!visible(&app,&crate::accounts::window_label(&f.accounts[1].id))?}));
            for (test, target, hide) in [
                (
                    "first_switch_background_viewport",
                    crate::accounts::window_label(&f.accounts[1].id),
                    false,
                ),
                ("single_activation_restores_viewport", label.clone(), true),
            ] {
                let w = app.get_window("main").unwrap();
                if hide {
                    w.hide().map_err(|e| e.to_string())?;
                }
                crate::sessions::activate(&app, &target);
                let expected = w
                    .inner_size()
                    .map_err(|e| e.to_string())?
                    .to_logical::<f64>(w.scale_factor().unwrap_or(1.))
                    .width;
                let script = format!("innerWidth>={}", expected - 2.);
                let mut full = false;
                for _ in 0..20 {
                    if eval(&app, &target, &script)? == "true" {
                        full = true;
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                result.push(json!({"test":test,"pass":full}));
            }
            crate::notify::from_account(
                &app,
                &label,
                "Teste isolado do Zeph",
                "Verificação do envio ao Windows; nenhum contato recebeu mensagem.",
                None,
                crate::notify::Source::Test,
            );
            for _ in 0..20 {
                if app
                    .state::<crate::notify::Recent>()
                    .records()
                    .iter()
                    .any(|n| n.source == crate::notify::Source::Test && n.status != "pending")
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
            crate::dlog::log("smoke: windows_notification_submission");
            result.push(json!({"test":"windows_notification_submission","pass":app.state::<crate::notify::Recent>().records().iter().any(|n|n.source==crate::notify::Source::Test && n.status=="submitted")}));
            // Exercise the real page constructor, not just the Rust test command:
            // plugin JS replacement used to silently invoke forbidden IPC here.
            let host = app.get_webview(&label).unwrap().window();
            host.minimize().map_err(|e| e.to_string())?;
            result.push(json!({"test":"minimized_account_is_not_foreground","pass":wait_until(||host.is_minimized().unwrap_or(false))&&!crate::sessions::account_focused(&app,&label)}));
            result.push(json!({"test":"minimized_document_is_hidden","pass":wait_until(||eval(&app,&label,"document.hidden").ok().as_deref()==Some("true"))}));
            let context=eval(&app,&label,"JSON.stringify({hidden:document.hidden,focused:document.hasFocus(),preferNative:window.__zephPreferNative,permission:Notification.permission})")?;
            crate::dlog::log(&format!("smoke: minimized browser context {context}"));
            for (test, hide) in [
                ("page_notification_while_minimized", false),
                ("page_notification_while_hidden_to_tray", true),
            ] {
                if hide {
                    host.hide().map_err(|e| e.to_string())?;
                    crate::sessions::layout(&app, host.label());
                }
                let previous = app
                    .state::<crate::notify::Recent>()
                    .records()
                    .iter()
                    .filter(|n| {
                        matches!(
                            n.source,
                            crate::notify::Source::Page | crate::notify::Source::WebView2
                        )
                    })
                    .count();
                eval(&app,&label,"new Notification('Teste isolado do Zeph',{body:'Verificação da rota do navegador com janela oculta.'});true")?;
                let delivered = wait_until(|| {
                    app.state::<crate::notify::Recent>()
                        .records()
                        .iter()
                        .filter(|n| {
                            matches!(
                                n.source,
                                crate::notify::Source::Page | crate::notify::Source::WebView2
                            ) && matches!(
                                n.status.as_str(),
                                "submitted" | "dismissed" | "activated"
                            )
                        })
                        .count()
                        > previous
                });
                result.push(json!({"test":test,"pass":delivered}));
            }
            let page_before = app
                .state::<crate::notify::Recent>()
                .records()
                .iter()
                .filter(|n| n.source == crate::notify::Source::Page)
                .count();
            eval(&app,&label,"ServiceWorkerRegistration.prototype.showNotification.call({},'Teste da rota de registro',{body:'Verificação isolada do encaminhamento ao aplicativo.'});true")?;
            result.push(json!({"test":"registration_notification_while_hidden_reaches_own_service","pass":wait_until(||app.state::<crate::notify::Recent>().records().iter().filter(|n|n.source==crate::notify::Source::Page&&matches!(n.status.as_str(),"submitted"|"dismissed"|"activated")).count()>page_before)}));
            let s = crate::settings::load(&app);
            let mut off = s.clone();
            off.notifications = false;
            crate::settings::save(&app, &off).map_err(|e| e.to_string())?;
            eval(
                &app,
                &label,
                "new Notification('Teste sem aviso',{body:'Desativado nas preferências.'});true",
            )?;
            result.push(json!({"test":"page_constructor_respects_notifications_disabled","pass":wait_until(||app.state::<crate::notify::Recent>().records().iter().any(|n|matches!(n.source,crate::notify::Source::Page|crate::notify::Source::WebView2)&&n.reason.as_deref()==Some("notifications_disabled")))}));
            crate::settings::save(&app, &s).map_err(|e| e.to_string())?;
            crate::sessions::activate(&app, &label);
            result.push(json!({"test":"restored_document_is_visible","pass":wait_until(||eval(&app,&label,"!document.hidden").ok().as_deref()==Some("true"))}));
            let mut tinted = crate::settings::load(&app);
            tinted.accent = "iris".into();
            tinted.motion = "reduced".into();
            crate::settings::save(&app, &tinted).map_err(|e| e.to_string())?;
            let _ = crate::settings::apply(&app, &tinted);
            let accent_is_iris = |view: &str| {
                eval(&app, view, "document.documentElement.dataset.accent==='iris'&&document.documentElement.dataset.motion==='reduced'&&getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()!==''")
                    .ok()
                    .as_deref()
                    == Some("true")
            };
            result.push(json!({"test":"accent_reaches_shell_and_settings","pass":wait_until(||accent_is_iris("shell-main")&&accent_is_iris("settings"))}));
            result.push(json!({"test":"accent_reaches_whatsapp_page","pass":wait_until(||eval(&app,&label,"document.documentElement.style.getPropertyValue('--zeph-accent')==='#a08bf5'").ok().as_deref()==Some("true"))}));
            #[cfg(windows)]
            {
                crate::sessions::close_panel(&app);
                crate::sessions::activate(&app, &label);
                result.push(mode_menu(&app)?);
                result.push(drag_tab(&app)?);
                result.push(tray_menu(&app)?);
            }
            for step in 0..12 {
                eval(&app,&label,"window.__closeStress=new Notification('Teste de encerramento',{body:'Evento sintético para verificar a interface.'});window.__closeStress.close();window.__TAURI__.core.invoke('set_unread',{title:'WhatsApp',settled:true});true")?;
                crate::sessions::activate(&app, &crate::accounts::window_label(&b.id));
                crate::sessions::open_panel(&app, Some("main")).map_err(|e| e.to_string())?;
                crate::sessions::close_panel(&app);
                crate::sessions::activate(&app, &label);
                if eval(&app, &label, "1+1")? != "2" {
                    return Err(format!("UI stalled after notification close, cycle {step}"));
                }
            }
            result.push(json!({"test":"notification_close_with_account_panel_navigation_12_cycles","pass":true}));
            let panel = app.get_webview("settings").ok_or("missing local panel")?;
            crate::dlog::log("smoke: password_validation");
            result.push(json!({"test":"password_validation","pass":tauri::async_runtime::block_on(crate::commands::set_app_lock_password(panel.clone(),app.clone(),"abc".into(),"abc".into())).is_err()&&tauri::async_runtime::block_on(crate::commands::set_app_lock_password(panel.clone(),app.clone(),"test-pass".into(),"mismatch".into())).is_err()}));
            tauri::async_runtime::block_on(crate::commands::set_app_lock_password(
                panel.clone(),
                app.clone(),
                "smoke-old".into(),
                "smoke-old".into(),
            ))?;
            crate::dlog::log("smoke: password_stored_as_argon2id");
            result.push(json!({"test":"password_stored_as_argon2id","pass":crate::applock::load(&app).password_phc.is_some_and(|p|p.starts_with("$argon2id$")&&!p.contains("smoke-old"))}));
            crate::dlog::log("smoke: password_change_requires_current");
            result.push(json!({"test":"password_change_requires_current","pass":tauri::async_runtime::block_on(crate::commands::change_app_lock_password(panel.clone(),app.clone(),"wrong".into(),"smoke-new".into(),"smoke-new".into())).is_err()}));
            tauri::async_runtime::block_on(crate::commands::change_app_lock_password(
                panel.clone(),
                app.clone(),
                "smoke-old".into(),
                "smoke-new".into(),
                "smoke-new".into(),
            ))?;
            crate::commands::set_app_lock_options(panel.clone(), app.clone(), true, true, 120)?;
            let config = crate::applock::load(&app);
            crate::dlog::log("smoke: lock_preferences_persist");
            result.push(json!({"test":"lock_preferences_persist","pass":config.lock_on_launch&&config.lock_on_hide&&config.idle_secs==120}));
            // Off again: at an unattended computer the idle lock would act mid-run.
            crate::commands::set_app_lock_options(panel.clone(), app.clone(), true, true, 0)?;
            // From the page, which also takes its permission to call the command.
            let auto = |password: &str| {
                let call = format!("window.__auto='';invoke('set_auto_unlock',{{password:{password:?}}}).then(()=>window.__auto='ok',e=>window.__auto=String(e));true");
                let answer = || eval(&app, "settings", "window.__auto").unwrap_or_default();
                let _ = eval(&app, "settings", &call);
                wait_until(|| answer().len() > 2);
                answer()
            };
            let wrong = auto("wrong");
            let refused = !wrong.contains("ok")
                && !wrong.contains("allowed")
                && !crate::applock::load(&app).auto_unlock;
            let right = auto("smoke-new");
            let c = crate::applock::load(&app);
            result.push(json!({"test":"auto_unlock_takes_the_current_password","pass":refused&&c.auto_unlock&&c.password_len==9,"wrong":wrong,"right":right}));
            crate::dlog::log("smoke: on_the_page");
            let other = crate::accounts::window_label(&b.id);
            result.extend(on_the_page(&app, &label, &other)?);
            result.push(translation(&app, &label)?);
            crate::sessions::detach(&app, &b.id)?;
            // Like the file preview: a window that is its own page.
            let data = app.path().app_data_dir().map_err(|e| e.to_string())?;
            let page = tauri::WebviewUrl::App("preview.html".into());
            let own = tauri::WebviewWindowBuilder::new(&app, "preview", page)
                .data_directory(data.join("management"))
                .build()
                .map_err(|e| e.to_string())?;
            crate::lock::lock_now(&app);
            if !wait_until(|| {
                !crate::lock::is_unlocked(&app)
                    && !app.get_window("main").unwrap().is_visible().unwrap_or(true)
            }) {
                return Err("lock did not hide main window".into());
            }
            crate::dlog::log("smoke: lock_hides_all_hosts");
            result.push(json!({"test":"lock_hides_all_hosts","pass":!app.get_window("main").unwrap().is_visible().unwrap_or(true)&&!app.get_window(&format!("detached-{}",b.id)).unwrap().is_visible().unwrap_or(true)&&app.get_window("lock").is_none_or(|w|!w.is_visible().unwrap_or(false))}));
            crate::lock::lock_now(&app); // Repeated lock must preserve the hidden-host list.
            let target = crate::accounts::window_label(&b.id);
            crate::sessions::activate(&app, &target);
            crate::sessions::open_panel(&app, Some("main")).map_err(|e| e.to_string())?;
            eval(&app, &label, "true")?;
            crate::mode_menu::open_tray(&app, (600, 600));
            let locked = "document.querySelectorAll('button').length+' '+document.body.innerText.includes('Conta')";
            let hidden = wait_until(|| {
                eval(&app, crate::mode_menu::LABEL, locked).ok().as_deref() == Some("\"3 false\"")
            });
            result.push(json!({"test":"tray_menu_names_nobody_while_locked","pass":hidden,"seen":eval(&app, crate::mode_menu::LABEL, locked)}));
            crate::mode_menu::close(&app, false);
            wait_until(|| app.get_window(crate::mode_menu::LABEL).is_none());
            crate::dlog::log("smoke: locked_activation_and_panel_do_not_reveal_accounts");
            result.push(json!({"test":"locked_activation_and_panel_do_not_reveal_accounts","pass":!app.get_window("main").unwrap().is_visible().unwrap_or(true)&&!app.get_window(&format!("detached-{}",b.id)).unwrap().is_visible().unwrap_or(true)}));
            if !wait_until(|| {
                eval(&app, "lock", "!!document.getElementById('unlock')")
                    .ok()
                    .as_deref()
                    == Some("true")
            }) {
                return Err("lock UI not ready".into());
            }
            result.push(
                json!({"test":"no_extension_on_the_lock_screen","pass":!has_probe(&app,"lock")}),
            );
            result.push(json!({"test":"accent_reaches_lock_screen","pass":wait_until(||accent_is_iris("lock"))}));
            let lock_view = app.get_webview("lock").ok_or("missing lock view")?;
            result.push(json!({"test":"disabled_biometric_cannot_unlock","pass":crate::commands::unlock_biometric(lock_view,app.clone()).is_err()&&!crate::lock::is_unlocked(&app)}));
            result.push(json!({"test":"remote_cannot_unlock","pass":tauri::async_runtime::block_on(crate::commands::unlock_password(app.get_webview(&label).unwrap(),app.clone(),"smoke-new".into())).is_err()&&!crate::lock::is_unlocked(&app)}));
            eval(&app,"lock","document.getElementById('password').value='wrong';document.getElementById('unlock').click();true")?;
            let wrong = wait_until(|| {
                eval(
                    &app,
                    "lock",
                    "document.getElementById('error').textContent.includes('Senha incorreta')",
                )
                .ok()
                .as_deref()
                    == Some("true")
            });
            crate::dlog::log("smoke: wrong_password_keeps_locked_portuguese_feedback");
            let shown = eval(&app, "lock", "document.getElementById('error').textContent").ok();
            result.push(json!({"test":"wrong_password_keeps_locked_portuguese_feedback","pass":wrong&&!crate::lock::is_unlocked(&app),"shown":shown}));
            eval(&app,"lock","document.getElementById('password').value='smoke-new';document.getElementById('unlock').click();true")?;
            let hidden = !own.is_visible().unwrap_or(true);
            let unlocked = wait_until(|| {
                crate::lock::is_unlocked(&app)
                    && app
                        .get_window(&format!("detached-{}", b.id))
                        .unwrap()
                        .is_visible()
                        .unwrap_or(false)
            });
            // Focus events of the restored windows arrive late: read the account
            // that is active once they are done, not a value on the way there.
            std::thread::sleep(Duration::from_millis(1000));
            let pending = *app
                .state::<crate::accounts::ActiveAccount>()
                .lock()
                .unwrap()
                == target;
            crate::dlog::log("smoke: correct_password_restores_pending_account");
            let active = app
                .state::<crate::accounts::ActiveAccount>()
                .lock()
                .unwrap()
                .clone();
            let back = own.is_visible().unwrap_or(false) && visible(&app, "preview")?;
            result.push(json!({"test":"own_window_hides_with_the_lock_and_comes_back","pass":hidden&&back,"hidden":hidden,"back":back}));
            own.destroy().map_err(|e| e.to_string())?;
            result.push(json!({"test":"correct_password_restores_pending_account","pass":unlocked&&pending,"unlocked":crate::lock::is_unlocked(&app),"detached_shown":app.get_window(&format!("detached-{}",b.id)).map(|w|w.is_visible().unwrap_or(false)),"active":active,"expected":target}));
            crate::dlog::log("smoke: reattach after authentication begin");
            crate::sessions::attach(&app, &b.id)?;
            crate::dlog::log("smoke: reattach after authentication end");
            crate::dlog::log("smoke: close to tray begin");
            app.get_window("main")
                .unwrap()
                .close()
                .map_err(|e| e.to_string())?;
            crate::dlog::log("smoke: close_to_tray_locks_when_enabled");
            result.push(json!({"test":"close_to_tray_locks_when_enabled","pass":wait_until(||!crate::lock::is_unlocked(&app)&&!app.get_window("main").unwrap().is_visible().unwrap_or(true))}));
            std::thread::sleep(Duration::from_millis(300));
            result.push(json!({"test":"hide_lock_does_not_prompt_until_reopen","pass":app.get_window("lock").is_none_or(|w|!w.is_visible().unwrap_or(false))}));
            // Two gates: the page drops its own notifications while locked, and the
            // app refuses one that a page sends anyway.
            let records = || app.state::<crate::notify::Recent>().records().len();
            let before = records();
            let page_knows = wait_until(|| {
                eval(&app, &label, "window.__zephLocked===true")
                    .ok()
                    .as_deref()
                    == Some("true")
            });
            eval(
                &app,
                &label,
                "new Notification('Teste bloqueado',{body:'Não deve aparecer no Windows.'});true",
            )?;
            std::thread::sleep(Duration::from_millis(1000));
            let page_silent = records() == before;
            eval(
                &app,
                &label,
                "window.__TAURI__.core.invoke('notify',{title:'Teste bloqueado',body:'Não deve aparecer no Windows.',epoch:window.__zephNotificationEpoch||0});true",
            )?;
            let refused = wait_until(|| records() > before)
                && app
                    .state::<crate::notify::Recent>()
                    .records()
                    .first()
                    .is_some_and(|n| {
                        n.status == "suppressed" && n.reason.as_deref() == Some("locked")
                    });
            result.push(json!({"test":"incoming_browser_notification_suppressed_while_locked","pass":page_knows&&page_silent&&refused,"page_knows":page_knows,"page_silent":page_silent,"refused":refused}));
            result.push(json!({"test":"lock_removes_existing_windows_notification_history","pass":wait_until(||{
                use windows::{core::HSTRING,UI::Notifications::ToastNotificationManager};
                ToastNotificationManager::History().and_then(|h|h.GetHistoryWithId(&HSTRING::from(&app.config().identifier))).and_then(|h|h.Size()).is_ok_and(|size|size==0)
            })}));
            crate::window::show_main(&app);
            result.push(json!({"test":"reopen_locked_app_prompts_without_revealing_account","pass":wait_until(||app.get_window("lock").is_some_and(|w|w.is_visible().unwrap_or(false)))&&!app.get_window("main").unwrap().is_visible().unwrap_or(true)}));
            // With the password's length known, it needs no Enter.
            crate::dlog::log("smoke: a_complete_password_unlocks_without_enter");
            let typed = |text: &str| {
                eval(&app, "lock", &format!("(p=>{{p.value='';for(const c of {text:?}){{p.value+=c;p.dispatchEvent(new InputEvent('input',{{data:c,inputType:'insertText',bubbles:true}}))}}return true}})(document.getElementById('password'))"))
            };
            let error = || {
                eval(
                    &app,
                    "lock",
                    "document.getElementById('error').textContent!==''",
                )
                .ok()
                .as_deref()
                    == Some("true")
            };
            let known = crate::applock::load(&app).password_len;
            // The page asks for the length as it loads.
            std::thread::sleep(Duration::from_millis(700));
            typed("smoke-ne")?;
            std::thread::sleep(Duration::from_millis(500));
            let waits = !error() && !crate::lock::is_unlocked(&app);
            typed("smoke-nex")?;
            let refuses = wait_until(error) && !crate::lock::is_unlocked(&app);
            typed("smoke-new")?;
            let opens = wait_until(|| crate::lock::is_unlocked(&app));
            result.push(json!({"test":"a_complete_password_unlocks_without_enter","pass":known==9&&waits&&refuses&&opens,"known":known,"waits":waits,"refuses":refuses,"opens":opens}));
            // Unlocking runs later on the main thread: a needless second call
            // could land after the lock below and undo it.
            if !crate::lock::is_unlocked(&app) {
                crate::lock::unlock(&app);
            }
            if !wait_until(|| crate::lock::is_unlocked(&app)) {
                return Err("unlock did not complete".into());
            }
            let visual_count = app
                .state::<crate::notify::Recent>()
                .records()
                .iter()
                .filter(|n| n.source == crate::notify::Source::Visual)
                .count();
            crate::notify::visual_signal(&app, &label, "delayed-before-lock", true, Some(false));
            crate::lock::lock_on_hide(&app);
            if !wait_until(|| !crate::lock::is_unlocked(&app)) {
                return Err("silent lock did not complete".into());
            }
            crate::lock::unlock(&app);
            if !wait_until(|| crate::lock::is_unlocked(&app)) {
                return Err("unlock did not complete".into());
            }
            std::thread::sleep(Duration::from_millis(2100));
            result.push(json!({"test":"delayed_notification_not_replayed_after_lock_unlock","pass":app.state::<crate::notify::Recent>().records().iter().filter(|n|n.source==crate::notify::Source::Visual).count()==visual_count}));
            let stale = app
                .state::<crate::notify::Recent>()
                .epoch()
                .saturating_sub(1);
            crate::commands::notify(
                app.get_webview(&label).unwrap(),
                app.clone(),
                "Evento antigo".into(),
                "Conversão de ícone atrasada".into(),
                None,
                Some(stale),
                None,
            );
            result.push(json!({"test":"stale_page_icon_notification_not_replayed_after_unlock","pass":app.state::<crate::notify::Recent>().records().first().is_some_and(|n|n.status=="suppressed"&&n.reason.as_deref()==Some("locked"))}));
            crate::dlog::log("smoke: disable_lock_requires_current_password");
            result.push(json!({"test":"disable_lock_requires_current_password","pass":tauri::async_runtime::block_on(crate::commands::disable_app_lock(panel.clone(),app.clone(),"wrong".into())).is_err()}));
            tauri::async_runtime::block_on(crate::commands::disable_app_lock(
                panel,
                app.clone(),
                "smoke-new".into(),
            ))?;
            crate::dlog::log("smoke: disable_clears_hash_and_biometrics");
            result.push(json!({"test":"disable_clears_hash_and_biometrics","pass":crate::applock::load(&app)==crate::applock::AppLockConfig::default()}));

            if let Some(slot) = extension_slot(&app)? {
                let panel = app.get_webview("settings").ok_or("missing local panel")?;
                let left = crate::extensions::remove_extension(panel, app.clone(), slot)?;
                let left = serde_json::to_value(left).map_err(|e| e.to_string())?;
                result.push(json!({"test":"a_removed_extension_leaves_the_list","pass":left["items"]==json!([])&&left["restart"]==crate::extensions::active()}));
            }

            // Isolated, finite stall validates the diagnostic path itself.
            let (tx, rx) = std::sync::mpsc::channel();
            app.run_on_main_thread(move || {
                let _health = crate::ui_health::enter("synthetic stall test");
                std::thread::sleep(Duration::from_millis(7200));
                let _ = tx.send(());
            })
            .map_err(|e| e.to_string())?;
            let recovered = rx.recv_timeout(Duration::from_secs(12)).is_ok();
            let log = std::env::var_os("ZEPH_SMOKE_REPORT")
                .map(std::path::PathBuf::from)
                .map(|p| p.with_extension("log"));
            result.push(json!({"test":"ui_heartbeat_detects_stall_and_recovers","pass":recovered&&wait_until(||log.as_ref().and_then(|p|std::fs::read_to_string(p).ok()).is_some_and(|s|s.contains("ui: heartbeat delayed;")&&s.contains("ui: heartbeat recovered")))}));

            Ok(())
        })();
        if let Err(e) = run {
            crate::dlog::log("smoke: native_smoke");
            result.push(json!({"test":"native_smoke","pass":false,"error":e}));
        }
        let passed = result.iter().all(|r| r["pass"] == true);
        if let Some(path) = std::env::var_os("ZEPH_SMOKE_REPORT") {
            let _ = std::fs::write(
                path,
                serde_json::to_string_pretty(&json!({"passed":passed,"checks":result})).unwrap(),
            );
        }
        app.exit(if passed { 0 } else { 1 });
    });
}

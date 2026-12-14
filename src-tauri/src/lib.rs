mod favorites;
mod files;
mod icons;
mod memory;
mod orb_bitmap;
mod orb_native;
mod patches;
mod process;
mod engine_detect;
mod renpy;
mod cdp_auto;
mod nw_inject;
mod session_cleanup;
mod unity_mono;
mod unity_mono_mem;
mod webjson;
mod window_ctl;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(memory::AppMemory::new())
        .setup(|app| {
            window_ctl::terminate_other_yofu_instances();
            orb_native::set_app_handle(app.handle().clone());
            window_ctl::install_app_icon(app.handle());
            cdp_auto::start_process_watcher();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            process::list_processes,
            process::get_process_window_rect,
            process::get_foreground_target,
            cdp_auto::cdp_list_watched,
            cdp_auto::cdp_register_app,
            files::file_meta,
            files::read_file_b64,
            files::write_file_b64,
            files::read_text_file,
            files::write_text_file,
            favorites::load_favorites,
            favorites::save_favorites,
            favorites::load_json,
            favorites::save_json,
            patches::load_patch,
            patches::save_patch,
            patches::upsert_patch_entry,
            patches::patch_file_bytes,
            renpy::renpy_detect,
            renpy::renpy_inject_bridge,
            renpy::renpy_list_vars,
            renpy::renpy_set_var,
            renpy::renpy_ping,
            engine_detect::detect_engine,
            unity_mono::unity_mono_detect,
            unity_mono::unity_mono_parse,
            unity_mono::unity_mono_search,
            unity_mono::unity_mono_inspect,
            unity_mono_mem::unity_mono_attach,
            unity_mono_mem::unity_mono_detach,
            unity_mono_mem::unity_mono_resolve_field,
            unity_mono_mem::unity_mono_read_field,
            unity_mono_mem::unity_mono_write_field,
            unity_mono_mem::unity_mono_bridge_status,
            webjson::web_detect,
            webjson::web_relaunch_with_cdp,
            webjson::web_cdp_connect,
            webjson::web_scout,
            webjson::web_set_var,
            webjson::web_find_saves,
            webjson::web_read_save_json,
            webjson::web_write_save_json,
            nw_inject::nw_install_hook,
            nw_inject::nw_uninstall_hook,
            nw_inject::nw_get_variables,
            nw_inject::nw_set_variable,
            nw_inject::nw_hook_ping,
            nw_inject::nw_connect,
            nw_inject::nw_activate_cdp,
            nw_inject::nw_activate_live,
            session_cleanup::cleanup_session_cmd,
            session_cleanup::purge_hooks_cmd,
            icons::get_file_icon,
            orb_native::show_native_orb,
            orb_native::hide_native_orb,
            window_ctl::set_always_on_top,
            window_ctl::set_decorations,
            window_ctl::show_orb_on_game,
            window_ctl::hide_orb_window,
            window_ctl::close_orb_window,
            window_ctl::orb_open_panel,
            window_ctl::show_panel_near_orb,
            window_ctl::hide_panel_window,
            window_ctl::collapse_panel_to_orb,
            window_ctl::enter_overlay_mode,
            window_ctl::enter_game_overlay,
            window_ctl::expand_game_overlay,
            window_ctl::enter_studio_mode,
            window_ctl::show_main,
            window_ctl::hide_main,
            memory::session::attach_process,
            memory::session::attach_file,
            memory::session::detach,
            memory::session::disconnect_and_cleanup,
            memory::session::get_session_info,
            memory::session::first_scan,
            memory::session::next_scan,
            memory::session::read_values,
            memory::session::write_value,
            memory::session::set_frozen,
            memory::session::list_frozen,
            memory::session::memory_stats,
            memory::session::save_attached_file,
            memory::session::read_memory,
        ])
        .build(tauri::generate_context!())
        .expect("error while building YOFU")
        .run(|app_handle, event| {
            match event {
                tauri::RunEvent::Ready => {
                    window_ctl::install_app_icon(app_handle);
                }
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit => {
                    session_cleanup::cleanup_on_app_exit();
                }
                tauri::RunEvent::WindowEvent { label, event, .. } => {
                    if label == "main" {
                        if let tauri::WindowEvent::CloseRequested { .. } = event {
                            session_cleanup::cleanup_on_app_exit();
                        }
                    }
                }
                _ => {}
            }
        });
}

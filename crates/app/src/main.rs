use tauri::webview::PageLoadEvent;

fn main() {
    tauri::Builder::default()
        .on_page_load(|_webview, payload| {
            if payload.event() == PageLoadEvent::Finished {
                println!("croesus-app: page loaded {}", payload.url());
            }
        })
        .run(tauri::generate_context!())
        .expect("the window could not be started");
}

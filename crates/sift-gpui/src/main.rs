#[cfg(target_os = "linux")]
mod app;

fn main() {
    let args = match sift_gpui::library::parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(err) => {
            eprintln!("sift-gpui: {err}");
            std::process::exit(2);
        }
    };
    #[cfg(target_os = "linux")]
    {
        if let Err(err) = app::run(args.root, args.limit) {
            eprintln!("sift-gpui: {err}");
            std::process::exit(1);
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        eprintln!("sift-gpui targets Linux Wayland first; this platform is not wired yet");
        std::process::exit(1);
    }
}

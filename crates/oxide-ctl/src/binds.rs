//! `oxide-ctl binds [--json]`: every shortcut with what it does (the shell's shortcut sheet reads the JSON form).
use oxide_ipc::{call, Request, Response};

pub fn cmd(args: &[String]) -> ! {
    // the running compositor knows the live binds; without one, the file on disk
    let list = match call(&Request::Binds) {
        Ok(Response::Binds { binds }) => binds,
        _ => oxide_config::Config::load().unwrap_or_default().bind_list(),
    };
    if args.iter().any(|a| a == "--json") {
        println!("{}", serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()));
    } else {
        let mut cats: Vec<&str> = vec![];
        for b in &list {
            if !cats.contains(&b.category.as_str()) {
                cats.push(&b.category);
            }
        }
        for c in cats {
            println!("{c}");
            for b in list.iter().filter(|b| b.category == c) {
                let combo = if b.mods.is_empty() { b.key.clone() } else { format!("{}+{}", b.mods, b.key) };
                println!("  {combo:<28} {}", b.desc);
            }
        }
    }
    std::process::exit(0)
}

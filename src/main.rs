use std::{sync::{Arc, Mutex}, time::Duration};

use anyhow::Result;
use crate::{config::Config, tracker::Tracker, win::{get_process_by_name_fuzzy, get_running_processes}};

mod config;
mod tracker;
mod win;

const CONFIG_PATH: &'static str = "config.json";
const TRACKER_PATH: &'static str = "tracker.json";

fn main() -> Result<()> {
    let config = Arc::new(Mutex::new(Config::read_or_default(CONFIG_PATH)));
    let tracker = Arc::new(Mutex::new(Tracker::read_or_default(TRACKER_PATH, &*config.lock().unwrap())));
    let should_quit = Arc::new(Mutex::new(false));

    {
        let mut config = config.lock().unwrap();
        if !config.graceful_shutdown {
            tracker.lock().unwrap().end_all_sessions_with(config.time);
        }

        config.graceful_shutdown = false;
    }

    // Check thread
    let check_clone = config.clone();
    let quit_clone = should_quit.clone();
    let tracker_clone = tracker.clone();
    let check_handle = std::thread::spawn(move || {
        'outer: loop {
            let active_processes = get_running_processes().unwrap();
            tracker_clone.lock().unwrap().report_active_processes(&active_processes);
            check_clone.lock().unwrap().update_shutdown_clock();
            check_clone.lock().unwrap().try_write();

            let mut i = 0;
            let dur = Duration::from_secs_f64(check_clone.lock().unwrap().frequency / 10.0);
            while i < 10 {
                std::thread::sleep(dur);
                if *quit_clone.lock().unwrap() {
                    break 'outer;
                }
                i += 1;
            }
        }
    });

    let mut line = String::new();

    // REPL loop
    loop {
        line.clear();
        std::io::stdin().read_line(&mut line)?;

        let split = line.split(' ').map(|a| a.trim()).collect::<Vec<&str>>();

        if split.len() == 0 {
            continue;
        }

        match split[0] {
            "quit" => {
                break;
            },
            "freq" => {
                if split.len() < 2 {
                    println!("Freq expected argument");
                } else {
                    if let Ok(new_freq) = split[1].parse::<f64>() {
                        config.lock().unwrap().set_frequency(new_freq);
                        println!("Set update frequency to {}", new_freq);
                    } else {
                        println!("Failed to parse argument to freq, expected number")
                    }
                }
            },
            "track" => {
                if split.len() < 2 {
                    println!("Track expected argument")
                } else {
                    if let Some(process) = get_process_by_name_fuzzy(split[1]) {
                        if config.lock().unwrap().add_tracked(process.path.clone(), split[1].to_string()) {
                            tracker.lock().unwrap().track(&process.path, split[1]);
                            println!("Tracking {} (PID: {})", process.name, process.pid);
                        } else {
                            println!("Already tracking {} (PID: {})", process.name, process.pid);
                        }
                    } else {
                        println!("No process `{}` found", split[1]);
                    }
                }
            },
            "remove" => {
                if split.len() < 2 {
                    println!("Remove expected argument");
                } else {
                    if let Some(path) = config.lock().unwrap().remove_tracked_fuzzy(&split[1].to_string()) {
                        tracker.lock().unwrap().untrack(&path);
                        println!("Stopped tracking {}", split[1]);
                    } else {
                        println!("Could not find `{}` on tracking list", split[1]);
                    }
                }
            },
            "list" => {
                println!("=== Tracked Processses ===");
                for process in &config.lock().unwrap().tracked_processes {
                    println!("> {} ({})", process.1, process.0);
                }
                println!("==========================");
            },
            "report" => {
                if split.len() < 2 {
                    println!("Report expected at least one argument");
                } else {
                    if let Some(report) = tracker.lock().unwrap().get_report_fuzzy(split[1]) {
                        println!("{}", report);
                    } else {
                        println!("Could not find `{}` on tracking list", split[1]);
                    }
                }
            },
            "rename" => {
                if split.len() < 3 {
                    println!("Rename expected two arguments");
                } else {
                    let mut renamed = 0;
                    for (_, ident) in config.lock().unwrap().tracked_processes.iter_mut() {
                        if *ident == split[1] {
                            *ident = split[2].to_string();
                            renamed += 1;
                            break;
                        }
                    }

                    for (_, entry) in tracker.lock().unwrap().tracked_processes.iter_mut() {
                        if entry.identifier == split[1] {
                            entry.identifier = split[2].to_string();
                            renamed += 1;
                            break;
                        }
                    }

                    if renamed != 2 {
                        eprintln!("Could not find a process with identifier `{}`", split[1]);
                    }
                }
            }
            _ => {
                println!("Unknown command {}", split[0]);
            }
        }
    }

    *should_quit.lock().unwrap() = true;
    check_handle.join().unwrap();
    config.lock().unwrap().shutdown_ready();
    config.lock().unwrap().write_to_file(CONFIG_PATH)?;
    tracker.lock().unwrap().end_all_sessions();
    Ok(())
}
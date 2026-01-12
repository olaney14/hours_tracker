use std::{collections::HashMap, fmt::Display, fs::{File, OpenOptions}, io::{Read, Write}, path::Path, time::SystemTime};
use anyhow::Result;
use chrono::TimeZone;
use serde_derive::{Deserialize, Serialize};

use crate::{config::Config, win::{self, Process}};

pub struct Report {
    pub application: String,
    pub total_time: f64,
    pub sessions: Vec<Session>
}

fn secs_as_time_string(mut secs: f64) -> String {
    let hours = (secs / (60.0 * 60.0)).floor() as u32;
    secs -= hours as f64 * 60.0 * 60.0;
    let minutes = (secs / 60.0).floor() as u32;
    secs -= minutes as f64 * 60.0;
    
    let mut out = String::new();
    let mut anything_written = false;

    if hours > 0 {
        out.push_str(&format!("{}h ", hours));
        anything_written = true;
    }

    if minutes > 0 {
        out.push_str(&format!("{}m ", minutes));
        anything_written = true;
    }

    if secs.floor() as u32 > 0 {
        out.push_str(&format!("{}s", secs.floor() as u32));
        anything_written = true;
    }

    if !anything_written {
        return "0s".to_string();
    }

    out
}

impl Display for Report {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let header = format!("=== Report for {} ===", self.application);
        let footer = "=".repeat(header.len());

        writeln!(f, "{}", header)?;

        for session in &self.sessions {
            writeln!(f, "> {}", session)?;
        }

        writeln!(f, "Total time: {}", secs_as_time_string(self.total_time))?;

        writeln!(f, "{}", footer)?;

        std::fmt::Result::Ok(())
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Session {
    pub start: f64,
    pub end: f64
}

impl Display for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let start_seconds = self.start.floor() as i64;
        let start_nanos = ((self.start - start_seconds as f64) * 1_000_000_000.0) as u32;
        let end_seconds = self.end.floor() as i64;
        let end_nanos = ((self.end - end_seconds as f64) * 1_000_000_000.0) as u32;

        let local_start = chrono::Local.timestamp_opt(start_seconds, start_nanos).unwrap();
        let local_end = chrono::Local.timestamp_opt(end_seconds, end_nanos).unwrap();
        let time = local_end.signed_duration_since(local_start).as_seconds_f64();

        write!(f, "{} - {} ({})", local_start.format("%d/%m/%Y %H:%M"), local_end.format("%d/%m/%Y %H:%M"), secs_as_time_string(time))
    }
}

#[derive(Serialize, Deserialize)]
pub struct TrackerEntry {
    pub session_active: bool,
    pub sessions: Vec<Session>,
    pub identifier: String,
}

impl TrackerEntry {
    pub fn generate_report(&self) -> Report {
        let mut total_time = 0.0f64;

        for session in &self.sessions {
            let end = if session.end == 0.0 { 
                SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64()
            } else { session.end };

            total_time += end - session.start;
        }

        Report {
            application: self.identifier.clone(),
            total_time,
            sessions: self.sessions.clone(),
        }
    }
}

#[derive(Serialize, Deserialize)]
pub struct Tracker {
    pub tracked_processes: HashMap<String, TrackerEntry>
}

impl Tracker {
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self> {
        let mut file = File::open(path)?;
        let mut source = String::new();
        file.read_to_string(&mut source)?;

        Ok(serde_json::from_str(&source)?)
    }

    pub fn read_or_default<P: AsRef<Path>>(path: P, config: &Config) -> Self {
        if let Ok(tracker) = Tracker::from_file(path) {
            return tracker;
        }

        let mut tracked_processes = HashMap::new();

        for (path, ident) in &config.tracked_processes {
            tracked_processes.insert(path.to_owned(), TrackerEntry {
                session_active: false,
                sessions: Vec::new(),
                identifier: ident.to_owned()
            });
        }

        Self {
            tracked_processes
        }
    }

    pub fn track(&mut self, path: &str, ident: &str) {
        self.tracked_processes.insert(path.to_owned(), TrackerEntry {
            session_active: false,
            sessions: Vec::new(),
            identifier: ident.to_owned()
        });
    }

    pub fn write_to_file<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        let mut file = OpenOptions::new().create(true).write(true).truncate(true).open(path)?;
        let json = serde_json::to_string(&self)?;
        file.write_all(json.as_bytes())?;

        Ok(())
    }

    fn try_write(&mut self) {
        if let Err(e) = self.write_to_file(crate::TRACKER_PATH) {
            eprintln!("Error writing tracker file: {}", e);
        }
    }

    pub fn untrack(&mut self, name: &str) -> bool {
        let ret = self.tracked_processes.remove(name).is_some();
        self.try_write();
        ret
    }

    pub fn get_report_fuzzy(&self, name: &str) -> Option<Report> {
        for (_, entry) in &self.tracked_processes {
            if win::strip_exe_suffix(&entry.identifier.to_lowercase()) == win::strip_exe_suffix(&name.to_lowercase()) {
                return Some(entry.generate_report())
            }
        }

        None
    }

    pub fn report_active_processes(&mut self, active: &Vec<Process>) {
        let mut needs_write = false;
        for (path, entry) in self.tracked_processes.iter_mut() {
            if let Some(_) = active.iter().find(|proc| proc.path == *path) {
                if !entry.session_active {
                    entry.session_active = true;
                    entry.sessions.push(Session {
                        start: SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64(),
                        end: 0.0
                    });
                    println!("New session began on {}", entry.identifier);
                } else {
                    entry.sessions.last_mut().unwrap().end = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64();
                }
                needs_write = true;
            } else {
                if entry.session_active {
                    entry.session_active = false;
                    let last = entry.sessions.last_mut().unwrap();
                    last.end = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64();
                    needs_write = true;
                    println!("Session on {} ended after {}", entry.identifier, secs_as_time_string(last.end - last.start));
                }
            }
        }

        if needs_write {
            self.try_write();
        }
    }

    pub fn end_all_sessions(&mut self) {
        self.end_all_sessions_with(SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64());
    }

    pub fn end_all_sessions_with(&mut self, time: f64) {
        for (_, entry) in self.tracked_processes.iter_mut() {
            if entry.session_active {
                entry.sessions.last_mut().unwrap().end = time;
                entry.session_active = false;
            }
        }
        self.try_write();
    }
}
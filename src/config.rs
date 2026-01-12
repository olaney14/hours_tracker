use std::{fs::{File, OpenOptions}, io::{Read, Write}, path::Path, time::SystemTime};
use anyhow::{Result};
use serde_derive::{Deserialize, Serialize};

use crate::win;

#[derive(Serialize, Deserialize)]
pub struct Config {
    pub tracked_processes: Vec<(String, String)>,
    pub frequency: f64,
    pub graceful_shutdown: bool,
    pub time: f64
}

impl Config {
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self> {
        let mut file = File::open(path)?;
        let mut source = String::new();
        file.read_to_string(&mut source)?;

        Ok(serde_json::from_str(&source)?)
    }

    pub fn read_or_default<P: AsRef<Path>>(path: P) -> Self {
        if let Ok(config) = Config::from_file(path) {
            return config;
        }

        Config::default()
    }

    pub fn write_to_file<P: AsRef<Path>>(&self, path: P) -> Result<()> {
        let mut file = OpenOptions::new().create(true).write(true).truncate(true).open(path)?;
        let json = serde_json::to_string(&self)?;
        file.write_all(json.as_bytes())?;

        Ok(())
    }

    pub fn try_write(&mut self) {
        if let Err(e) = self.write_to_file(crate::CONFIG_PATH) {
            eprintln!("Error writing config file: {}", e);
        }
    }

    /// Returns false if the process is already being tracked
    pub fn add_tracked(&mut self, name: String, ident: String) -> bool {
        //                                      vvvvvv ew
        if !self.tracked_processes.contains(&(name.clone(), ident.clone())) {
            self.tracked_processes.push((name, ident));
            self.try_write();
            return true;
        }

        false
    }

    pub fn remove_tracked_fuzzy(&mut self, name: &String) -> Option<String> {
        for i in 0..self.tracked_processes.len() {
            if win::strip_exe_suffix(&self.tracked_processes[i].1.to_lowercase()) == win::strip_exe_suffix(&name.to_lowercase()) {
                let removed = self.tracked_processes.remove(i);
                self.try_write();
                return Some(removed.0);
            }
        }

        None
    }

    pub fn set_frequency(&mut self, freq: f64) {
        self.frequency = freq;
        self.try_write();
    }

    pub fn update_shutdown_clock(&mut self) {
        self.time = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64()
    }

    pub fn shutdown_ready(&mut self) {
        self.update_shutdown_clock();
        self.graceful_shutdown = true;
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            frequency: 2.0,
            tracked_processes: Vec::new(),
            graceful_shutdown: true,
            time: 0.0
        }
    }
}
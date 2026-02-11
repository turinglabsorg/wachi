use eyre::Result;
use std::path::PathBuf;

use crate::chains::TxId;
use crate::config::WachiConfig;

pub struct TaskStorage {
    pub task_dir: PathBuf,
}

impl TaskStorage {
    pub fn for_tx(tx_id: &TxId) -> Result<Self> {
        let task_dir = WachiConfig::tasks_dir().join(tx_id.folder_name());
        std::fs::create_dir_all(&task_dir)?;
        Ok(TaskStorage { task_dir })
    }

    pub fn save_json<T: serde::Serialize>(&self, filename: &str, data: &T) -> Result<()> {
        let path = self.task_dir.join(filename);
        let json = serde_json::to_string_pretty(data)?;
        std::fs::write(&path, json)?;
        Ok(())
    }

    pub fn load_json<T: serde::de::DeserializeOwned>(&self, filename: &str) -> Result<Option<T>> {
        let path = self.task_dir.join(filename);
        if !path.exists() {
            return Ok(None);
        }
        let content = std::fs::read_to_string(&path)?;
        let data: T = serde_json::from_str(&content)?;
        Ok(Some(data))
    }

    pub fn list_files(&self) -> Result<Vec<String>> {
        let mut files = Vec::new();
        if self.task_dir.exists() {
            for entry in std::fs::read_dir(&self.task_dir)? {
                let entry = entry?;
                if let Some(name) = entry.file_name().to_str() {
                    if name.ends_with(".json") {
                        files.push(name.to_string());
                    }
                }
            }
        }
        files.sort();
        Ok(files)
    }

    /// List all task directories
    pub fn list_all_tasks() -> Result<Vec<TaskSummary>> {
        let tasks_dir = WachiConfig::tasks_dir();
        let mut tasks = Vec::new();

        if !tasks_dir.exists() {
            return Ok(tasks);
        }

        for entry in std::fs::read_dir(&tasks_dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                let storage = TaskStorage {
                    task_dir: entry.path(),
                };
                let files = storage.list_files().unwrap_or_default();
                tasks.push(TaskSummary {
                    folder: name,
                    files,
                });
            }
        }

        tasks.sort_by(|a, b| a.folder.cmp(&b.folder));
        Ok(tasks)
    }
}

#[derive(Debug, serde::Serialize)]
pub struct TaskSummary {
    pub folder: String,
    pub files: Vec<String>,
}

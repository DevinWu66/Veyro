use crate::model::Database;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const STORE_FILE: &str = "store.json";

#[derive(Debug, Clone)]
pub struct Store {
    data_dir: PathBuf,
}

impl Store {
    pub fn new(data_dir: impl Into<PathBuf>) -> Self {
        Self { data_dir: data_dir.into() }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn store_path(&self) -> PathBuf {
        self.data_dir.join(STORE_FILE)
    }

    pub fn load(&self) -> Result<Database, String> {
        fs::create_dir_all(&self.data_dir).map_err(|e| format!("创建数据目录失败: {e}"))?;
        let path = self.store_path();
        if !path.exists() {
            let db = Database::new();
            self.save(&db)?;
            return Ok(db);
        }
        let raw = fs::read_to_string(&path).map_err(|e| format!("读取配置失败: {e}"))?;
        let mut db: Database = match serde_json::from_str(&raw) {
            Ok(db) => db,
            Err(err) => {
                let backup = self.data_dir.join(format!("store.corrupt.{}.json", chrono::Utc::now().timestamp()));
                let _ = fs::copy(&path, &backup);
                return Err(format!("配置文件损坏，已备份至 {}: {err}", backup.display()));
            }
        };
        db.normalize();
        Ok(db)
    }

    pub fn save(&self, db: &Database) -> Result<(), String> {
        fs::create_dir_all(&self.data_dir).map_err(|e| format!("创建数据目录失败: {e}"))?;
        let path = self.store_path();
        let tmp = self.data_dir.join("store.json.tmp");
        let json = serde_json::to_string_pretty(db).map_err(|e| format!("序列化配置失败: {e}"))?;
        let mut file = fs::File::create(&tmp).map_err(|e| format!("写入临时配置失败: {e}"))?;
        file.write_all(json.as_bytes()).map_err(|e| format!("写入临时配置失败: {e}"))?;
        file.sync_all().map_err(|e| format!("刷新配置失败: {e}"))?;
        drop(file);
        if path.exists() {
            // std::fs::rename replaces the destination on Windows and Unix.
            fs::rename(&tmp, &path).map_err(|e| format!("替换配置文件失败: {e}"))?;
        } else {
            fs::rename(&tmp, &path).map_err(|e| format!("保存配置文件失败: {e}"))?;
        }
        Ok(())
    }

    pub fn export_backup(&self, db: &Database) -> Result<String, String> {
        serde_json::to_string_pretty(db).map_err(|e| format!("导出备份失败: {e}"))
    }

    pub fn import_backup(&self, raw: &str) -> Result<Database, String> {
        let mut db: Database = serde_json::from_str(raw).map_err(|e| format!("备份文件格式无效: {e}"))?;
        db.normalize();
        self.save(&db)?;
        Ok(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn loads_default_and_roundtrips() {
        let dir = tempdir().unwrap();
        let store = Store::new(dir.path());
        let mut db = store.load().unwrap();
        assert_eq!(db.groups.len(), 1);
        db.settings.theme = "dark".into();
        store.save(&db).unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.settings.theme, "dark");
        let raw = store.export_backup(&loaded).unwrap();
        assert!(raw.contains("schemaVersion"));
    }

    #[test]
    fn normalizes_orphan_profiles() {
        let dir = tempdir().unwrap();
        let store = Store::new(dir.path());
        let mut db = Database::new();
        let mut p = crate::model::Profile::default();
        p.group_id = "missing".into();
        db.profiles.push(p);
        db.normalize();
        assert_eq!(db.profiles[0].group_id, "default");
        assert!(!db.profiles[0].id.is_empty());
        store.save(&db).unwrap();
        assert!(store.load().is_ok());
    }
}

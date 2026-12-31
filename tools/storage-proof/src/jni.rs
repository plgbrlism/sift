use crate::sqlite;
use crate::session::{metadata, run_session};
use crate::{FileLock, atomic_write, failpoint_journal, sleep_ms, write_envelope_atomic};
use jni::EnvUnowned;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JObject, JString};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_storageprobe_ProbeActivity_runNative<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    root: JString<'caller>,
    result: JString<'caller>,
    local_cache: JString<'caller>,
    device_json: JString<'caller>,
) -> JString<'caller> {
    let outcome = unowned_env.with_env(|env| -> Result<_, jni::errors::Error> {
        let msg = (|| -> Result<String, String> {
            let root = root.to_string();
            let result = result.to_string();
            let local_cache = local_cache.to_string();
            let device_json = device_json.to_string();
            let device: Value = serde_json::from_str(&device_json).unwrap_or(Value::Null);
            let report = run_session(
                Path::new(&root),
                Path::new(&result),
                Path::new(&local_cache),
                device,
                Duration::from_secs(300),
            )?;
            Ok(serde_json::to_string(&report).unwrap_or_else(|e| format!("serialize error: {e}")))
        })();
        JString::from_str(
            env,
            msg.unwrap_or_else(|e| format!("error: {e}")),
        )
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_storageprobe_ProbeActivity_runLockHold<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    lock_path: JString<'caller>,
    ready_path: JString<'caller>,
    hold_ms: jni::sys::jlong,
) -> JString<'caller> {
    let outcome = unowned_env.with_env(|env| -> Result<_, jni::errors::Error> {
        let msg = (|| -> Result<String, String> {
            let lock_path = lock_path.to_string();
            let ready_path = ready_path.to_string();
            let _lock = FileLock::acquire(Path::new(&lock_path))?;
            atomic_write(Path::new(&ready_path), b"ready", None)?;
            sleep_ms(hold_ms.max(0) as u64);
            Ok("released".into())
        })();
        JString::from_str(env, msg.unwrap_or_else(|e| format!("error: {e}")))
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_storageprobe_ProbeActivity_runFailpointJournal<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    root: JString<'caller>,
    point: JString<'caller>,
) -> JString<'caller> {
    let outcome = unowned_env.with_env(|env| -> Result<_, jni::errors::Error> {
        let msg = (|| -> Result<String, String> {
            let root = root.to_string();
            let point = point.to_string();
            failpoint_journal(Path::new(&root), &point)?;
            Ok("completed without process exit".into())
        })();
        JString::from_str(env, msg.unwrap_or_else(|e| format!("error: {e}")))
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_storageprobe_ProbeActivity_runSqliteCrash<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    db_path: JString<'caller>,
    rows: jni::sys::jint,
) -> JString<'caller> {
    let outcome = unowned_env.with_env(|env| -> Result<_, jni::errors::Error> {
        let msg = (|| -> Result<String, String> {
            let db_path = db_path.to_string();
            sqlite::crash_inside(Path::new(&db_path), rows.max(1) as usize)?;
            Ok("completed without process exit".into())
        })();
        JString::from_str(env, msg.unwrap_or_else(|e| format!("error: {e}")))
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_storageprobe_ProbeActivity_runSqliteCheck<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    db_path: JString<'caller>,
) -> JString<'caller> {
    let outcome = unowned_env.with_env(|env| -> Result<_, jni::errors::Error> {
        let msg = (|| -> Result<String, String> {
            let db_path = db_path.to_string();
            let value = sqlite::check(Path::new(&db_path))?;
            Ok(serde_json::to_string(&value).unwrap_or_else(|e| format!("serialize error: {e}")))
        })();
        JString::from_str(env, msg.unwrap_or_else(|e| format!("error: {e}")))
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_storageprobe_ProbeActivity_runAtomicFailpoint<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    path: JString<'caller>,
    point: JString<'caller>,
    generation: jni::sys::jlong,
    size: jni::sys::jint,
) -> JString<'caller> {
    let outcome = unowned_env.with_env(|env| -> Result<_, jni::errors::Error> {
        let msg = (|| -> Result<String, String> {
            let path = path.to_string();
            let point = point.to_string();
            write_envelope_atomic(
                Path::new(&path),
                generation.max(0) as u64,
                size.max(1) as usize,
                Some(&point),
            )?;
            Ok("completed without process exit".into())
        })();
        JString::from_str(env, msg.unwrap_or_else(|e| format!("error: {e}")))
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_storageprobe_ProbeActivity_metadata<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) -> JString<'caller> {
    let outcome = unowned_env.with_env(|env| -> Result<_, jni::errors::Error> {
        let text = serde_json::to_string(&metadata()).unwrap_or_else(|_| "{}".into());
        JString::from_str(env, text)
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

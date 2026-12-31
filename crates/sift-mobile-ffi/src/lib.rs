pub mod protocol;
pub mod session;

use jni::EnvUnowned;
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{JObject, JString};
use std::panic::{AssertUnwindSafe, catch_unwind};

fn jstring_result<'local>(
    env: &mut jni::Env<'local>,
    response: String,
) -> jni::errors::Result<JString<'local>> {
    JString::from_str(env, response)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_android_SiftNative_nativeHello<'local>(
    mut env: EnvUnowned<'local>,
    _thiz: JObject<'local>,
) -> JString<'local> {
    let outcome = env.with_env(|env| -> jni::errors::Result<JString<'_>> {
        let response = catch_unwind(AssertUnwindSafe(protocol::hello))
            .unwrap_or_else(|_| protocol::internal_panic_json());
        JString::from_str(env, response)
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

fn string_request<'a>(
    mut env: EnvUnowned<'a>,
    request: JString<'a>,
    call: impl FnOnce(&str) -> String,
) -> JString<'a> {
    let outcome = env.with_env(|env| -> jni::errors::Result<JString<'_>> {
        let response = if request.is_null() {
            protocol::null_request_json()
        } else {
            let text = request.to_string();
            catch_unwind(AssertUnwindSafe(|| call(&text)))
                .unwrap_or_else(|_| protocol::internal_panic_json())
        };
        JString::from_str(env, response)
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_android_SiftNative_nativeOpen<'local>(
    env: EnvUnowned<'local>,
    _thiz: JObject<'local>,
    request: JString<'local>,
) -> JString<'local> {
    string_request(env, request, protocol::open)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_android_SiftNative_nativeCall<'local>(
    env: EnvUnowned<'local>,
    _thiz: JObject<'local>,
    handle: jni::sys::jlong,
    request: JString<'local>,
) -> JString<'local> {
    string_request(env, request, |text| protocol::call(handle as u64, text))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_android_SiftNative_nativeStartJob<'local>(
    env: EnvUnowned<'local>,
    _thiz: JObject<'local>,
    handle: jni::sys::jlong,
    request: JString<'local>,
) -> JString<'local> {
    string_request(env, request, |text| {
        protocol::start_job(handle as u64, text)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sift_android_SiftNative_nativeClose<'local>(
    mut env: EnvUnowned<'local>,
    _thiz: JObject<'local>,
    handle: jni::sys::jlong,
) -> JString<'local> {
    let outcome = env.with_env(|env| -> jni::errors::Result<JString<'_>> {
        let response = catch_unwind(AssertUnwindSafe(|| protocol::close(handle as u64)))
            .unwrap_or_else(|_| protocol::internal_panic_json());
        jstring_result(env, response)
    });
    outcome.resolve::<ThrowRuntimeExAndDefault>()
}

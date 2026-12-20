//! Bagian khusus Android: cek & minta izin baca gambar lewat JNI.
use android_activity::AndroidApp;
use jni::{
    objects::{JObject, JString, JValue},
    JNIEnv, JavaVM,
};

fn with_env<T>(
    app: &AndroidApp,
    f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
) -> Option<T> {
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut _) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jni::sys::jobject) };
    f(&mut env, &activity).ok()
}

fn sdk_int(env: &mut JNIEnv) -> jni::errors::Result<i32> {
    env.get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?.i()
}

fn permission_name(sdk: i32) -> &'static str {
    if sdk >= 33 {
        "android.permission.READ_MEDIA_IMAGES"
    } else {
        "android.permission.READ_EXTERNAL_STORAGE"
    }
}

pub fn has_permission(app: &AndroidApp) -> bool {
    with_env(app, |env, activity| {
        let name = permission_name(sdk_int(env)?);
        let jstr: JString = env.new_string(name)?;
        let r = env
            .call_method(
                activity,
                "checkSelfPermission",
                "(Ljava/lang/String;)I",
                &[JValue::Object(&jstr)],
            )?
            .i()?;
        Ok(r == 0) // PERMISSION_GRANTED
    })
    .unwrap_or(false)
}

pub fn request_permission(app: &AndroidApp) {
    let _ = with_env(app, |env, activity| {
        let name = permission_name(sdk_int(env)?);
        let jstr: JString = env.new_string(name)?;
        let arr = env.new_object_array(1, "java/lang/String", &jstr)?;
        env.call_method(
            activity,
            "requestPermissions",
            "([Ljava/lang/String;I)V",
            &[JValue::Object(&arr), JValue::Int(1)],
        )?;
        Ok(())
    });
}

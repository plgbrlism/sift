package app.sift.android

internal object SiftNative {
    init {
        System.loadLibrary("sift_mobile_ffi")
    }

    external fun nativeHello(): String
    external fun nativeOpen(requestJson: String): String
    external fun nativeCall(handle: Long, requestJson: String): String
    external fun nativeStartJob(handle: Long, requestJson: String): String
    external fun nativeClose(handle: Long): String
}

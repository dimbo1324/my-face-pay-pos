pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

// Android Studio writes local.properties (git-ignored). A clean checkout, or `git clean -fdX`,
// has none: without ANDROID_HOME the SDK is looked for in the standard places and the file is
// written again, so the build and Android Studio need no manual step.
val sdkPointer = file("local.properties")

if (!sdkPointer.exists() && System.getenv("ANDROID_HOME") == null && System.getenv("ANDROID_SDK_ROOT") == null) {
    val home = System.getProperty("user.home")

    listOf("$home/AppData/Local/Android/Sdk", "$home/Library/Android/sdk", "$home/Android/Sdk")
        .map(::File)
        .firstOrNull { it.isDirectory }
        ?.let { sdkPointer.writeText("sdk.dir=${it.invariantSeparatorsPath.replace(":", "\\:")}\n") }
}

rootProject.name = "mobile-app"

include(":app")

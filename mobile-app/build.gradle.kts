plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.compose) apply false
    alias(libs.plugins.kover) apply false
}

val repositoryRoot: Directory = layout.projectDirectory.dir("..")
val ktlint: Configuration by configurations.creating

dependencies {
    ktlint(libs.ktlint.cli) {
        attributes {
            attribute(Bundling.BUNDLING_ATTRIBUTE, objects.named(Bundling.EXTERNAL))
        }
    }
}

// ktlint runs from the repository root so that file lists passed by the pre-commit hook
// (`-PktlintFiles=a.kt,b.kt`, paths relative to the root) resolve as given.
val ktlintTargets: List<String> =
    providers
        .gradleProperty("ktlintFiles")
        .map { files -> files.split(",").filter(String::isNotBlank) }
        .getOrElse(listOf("mobile-app/**/src/**/*.kt", "mobile-app/**/*.kts", "!**/build/**"))

fun JavaExec.configureKtlint(vararg extra: String) {
    group = "formatting"
    classpath = ktlint
    mainClass.set("com.pinterest.ktlint.Main")
    workingDir = repositoryRoot.asFile
    jvmArgs("--add-opens=java.base/java.lang=ALL-UNNAMED")
    args(
        listOf(*extra) +
            listOf(
                "--reporter=plain",
                "--reporter=checkstyle,output=out/reports/ktlint/ktlint.xml",
            ) +
            ktlintTargets,
    )
}

tasks.register<JavaExec>("ktlintCheck") {
    description = "Checks Kotlin sources and build scripts against ktlint_official."
    configureKtlint()
}

tasks.register<JavaExec>("ktlintFormat") {
    description = "Formats Kotlin sources and build scripts with ktlint_official."
    configureKtlint("--format")
}

import groovy.json.JsonSlurper
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.util.concurrent.TimeUnit

// Packages the terminal's models into the APK. models-storage/models.json is the single
// machine-readable list (name, URL, SHA-256, androidAsset); the licence register in
// models-storage/README.md documents the same checksums for humans. The file comes from
// the git-ignored models-storage/cache/, is verified here and is copied into a generated
// assets directory under build/ — never into src/main/assets. A missing or mismatching
// file fails the build; there is no fallback. The Android Gradle Plugin types are not visible
// to an applied script, so app/build.gradle.kts wires the task output into every variant.

class ModelDescriptor(
    val fileName: String,
    val sha256: String,
    val assetPath: String,
)

class ModelRegistry(
    private val registryJson: String,
) {
    fun androidModels(): List<ModelDescriptor> {
        val root = JsonSlurper().parseText(registryJson) as Map<*, *>
        val models = root["models"] as Map<*, *>
        return models.entries.mapNotNull { (name, entry) ->
            val fields = entry as Map<*, *>
            val assetPath = fields["androidAsset"] as String? ?: return@mapNotNull null
            require(!assetPath.startsWith("/") && ".." !in assetPath.split("/")) {
                "androidAsset of $name must be a relative path without '..': $assetPath"
            }
            val sha256 = fields["sha256"] as String
            require(sha256.matches(Regex("[0-9a-f]{64}"))) { "sha256 of $name is not 64 lowercase hex digits" }
            ModelDescriptor(name as String, sha256, assetPath)
        }
    }
}

abstract class PackageModelsTask : DefaultTask() {
    @get:Input
    abstract val checksums: MapProperty<String, String>

    @get:Input
    abstract val assetPaths: MapProperty<String, String>

    @get:Internal
    abstract val repositoryRoot: DirectoryProperty

    @get:InputFiles
    @get:PathSensitive(PathSensitivity.NONE)
    abstract val cachedFiles: ConfigurableFileCollection

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    @TaskAction
    fun packageModels() {
        val output = outputDir.get().asFile
        output.deleteRecursively()
        output.mkdirs()
        for ((fileName, expected) in checksums.get()) {
            val cached = cachedFile(fileName)
            if (!cached.isFile) {
                fetch(fileName)
            }
            check(cached.isFile) { "Model $fileName is still missing after the fetch: ${cached.path}" }
            val actual = sha256Of(cached)
            check(actual == expected) {
                "Model $fileName has SHA-256 $actual but models-storage/models.json expects $expected. " +
                    "Delete ${cached.path} and run: python -I models-storage/fetch_models.py $fileName"
            }
            val target = output.resolve(assetPaths.get().getValue(fileName))
            target.parentFile.mkdirs()
            cached.copyTo(target, overwrite = true)
            logger.lifecycle("Packaged model {} (SHA-256 verified)", fileName)
        }
    }

    private fun cachedFile(fileName: String): File =
        repositoryRoot.get().asFile.resolve("models-storage/cache/$fileName")

    private fun fetch(fileName: String) {
        val command = "python -I models-storage/fetch_models.py $fileName"
        val python = PYTHON_CANDIDATES.firstOrNull { runs(listOf(it, "--version")) }
        check(python != null) {
            "Model $fileName is missing from models-storage/cache and no Python was found to fetch it. " +
                "Install Python 3 and run from the repository root: $command"
        }
        logger.lifecycle("Model {} is not cached; running: {}", fileName, command)
        val succeeded = runs(listOf(python, "-I", "models-storage/fetch_models.py", fileName), echo = true)
        check(succeeded) { "Fetching $fileName failed. Fix the network or run from the repository root: $command" }
    }

    private fun runs(
        command: List<String>,
        echo: Boolean = false,
    ): Boolean =
        try {
            val process =
                ProcessBuilder(command)
                    .directory(repositoryRoot.get().asFile)
                    .redirectErrorStream(true)
                    .start()
            process.outputStream.close()
            val output = process.inputStream.bufferedReader().readText()
            val finished = process.waitFor(FETCH_TIMEOUT_MINUTES, TimeUnit.MINUTES)
            if (!finished) {
                process.destroyForcibly()
            }
            if (echo) {
                logger.lifecycle(output.trim())
            }
            finished && process.exitValue() == 0
        } catch (error: IOException) {
            logger.info("Could not run {}: {}", command.first(), error.message)
            false
        }

    private fun sha256Of(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(BLOCK_SIZE)
            while (true) {
                val read = input.read(buffer)
                if (read < 0) break
                digest.update(buffer, 0, read)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    private companion object {
        val PYTHON_CANDIDATES = listOf("python", "python3", "py")
        const val FETCH_TIMEOUT_MINUTES = 10L
        const val BLOCK_SIZE = 1 shl 16
    }
}

val modelsRepositoryRoot: Directory = rootProject.layout.projectDirectory.dir("..")

// Read through a provider so that Gradle tracks models.json as a configuration input: a plain
// File read would let a reused configuration cache keep the old model list.
val modelsRegistryText: String =
    providers.fileContents(modelsRepositoryRoot.file("models-storage/models.json")).asText.get()
val androidModels = ModelRegistry(modelsRegistryText).androidModels()

tasks.register<PackageModelsTask>("packageModels") {
    group = "build"
    description = "Verifies the terminal models and writes them to the generated assets directory."
    repositoryRoot.set(modelsRepositoryRoot)
    checksums.set(androidModels.associate { it.fileName to it.sha256 })
    assetPaths.set(androidModels.associate { it.fileName to it.assetPath })
    cachedFiles.from(androidModels.map { modelsRepositoryRoot.file("models-storage/cache/${it.fileName}") })
    outputDir.set(layout.buildDirectory.dir("generated/models"))
}

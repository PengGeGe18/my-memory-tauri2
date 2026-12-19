#!/usr/bin/env python3
"""为 Tauri 生成的 Android 工程注入 release 签名配置（幂等）。"""

import pathlib
import sys

GRADLE = pathlib.Path("src-tauri/gen/android/app/build.gradle.kts")

SIGNING_BLOCK = '''    signingConfigs {
        create("release") {
            val keystorePropertiesFile = rootProject.file("keystore.properties")
            val keystoreProperties = Properties()
            if (keystorePropertiesFile.exists()) {
                keystoreProperties.load(FileInputStream(keystorePropertiesFile))
                keyAlias = keystoreProperties["keyAlias"] as String
                keyPassword = keystoreProperties["keyPassword"] as String
                storeFile = file(keystoreProperties["storeFile"] as String)
                storePassword = keystoreProperties["password"] as String
            }
        }
    }

'''

RELEASE_HOOK = '''        getByName("release") {
            if (rootProject.file("keystore.properties").exists()) {
                signingConfig = signingConfigs.getByName("release")
            }'''


def main() -> int:
    if not GRADLE.exists():
        print(f"未找到 {GRADLE}，请先执行 tauri android init", file=sys.stderr)
        return 1

    source = GRADLE.read_text(encoding="utf-8")
    if "signingConfigs" in source:
        print("签名配置已存在，跳过")
        return 0
    if (
        "import java.util.Properties" not in source
        or "    buildTypes {" not in source
        or '        getByName("release") {' not in source
    ):
        print("Gradle 文件结构不符合预期，无法注入签名配置", file=sys.stderr)
        return 1

    source = source.replace(
        "import java.util.Properties",
        "import java.util.Properties\nimport java.io.FileInputStream",
        1,
    )
    source = source.replace("    buildTypes {", SIGNING_BLOCK + "    buildTypes {", 1)
    source = source.replace('        getByName("release") {', RELEASE_HOOK, 1)
    GRADLE.write_text(source, encoding="utf-8")
    print("已写入 release 签名配置")
    return 0


if __name__ == "__main__":
    sys.exit(main())

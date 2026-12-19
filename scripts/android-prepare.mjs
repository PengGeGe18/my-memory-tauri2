#!/usr/bin/env node
// 在 `tauri android init` 之后补齐 Android 工程：写入签名配置、覆盖启动图标。
// Tauri 2 不读签名环境变量，只认 keystore.properties + Gradle signingConfigs。
import { execFileSync } from 'node:child_process';
import {
  appendFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  writeFileSync,
} from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { tmpdir } from 'node:os';

const androidDir = resolve('src-tauri/gen/android');
const gradlePath = join(androidDir, 'app/build.gradle.kts');
const propsPath = join(androidDir, 'keystore.properties');
const iconsDir = resolve('src-tauri/icons/android');
const resDir = join(androidDir, 'app/src/main/res');

/** init 写出的是 CLI 默认图标，这里按目录覆盖成 app-icon.png 生成的启动图标 */
function patchIcons() {
  if (!existsSync(iconsDir)) {
    console.log('未找到 src-tauri/icons/android，跳过图标覆盖');
    return;
  }
  let count = 0;
  for (const entry of readdirSync(iconsDir, { withFileTypes: true })) {
    const from = join(iconsDir, entry.name);
    if (entry.isDirectory()) {
      cpSync(from, join(resDir, entry.name), { recursive: true, force: true });
      count++;
    } else if (entry.name.endsWith('.png') || entry.name.endsWith('.xml')) {
      cpSync(from, join(resDir, entry.name), { force: true });
      count++;
    }
  }
  console.log(`已覆盖 Android 启动图标（${count} 项）`);
}

function patchSigning() {
  const base64 = (
    process.env.ANDROID_KEY_BASE64 ||
    process.env.ANDROID_SIGNING_KEY_JKS_BASE64 ||
    ''
  ).trim();
  if (!base64) {
    console.log('未提供 ANDROID_KEY_BASE64，跳过签名配置，将构建未签名 APK');
    return false;
  }
  if (!existsSync(gradlePath)) {
    console.error(`未找到 ${gradlePath}，请先执行 tauri android init`);
    process.exit(1);
  }

  const storePassword = process.env.ANDROID_KEYSTORE_PASSWORD || '';
  if (!storePassword) {
    console.error('缺少 ANDROID_KEYSTORE_PASSWORD');
    process.exit(1);
  }
  const alias = process.env.ANDROID_KEY_ALIAS || 'upload';
  let keyPassword = process.env.ANDROID_KEY_PASSWORD || storePassword;

  const storeFile =
    process.env.ANDROID_KEYSTORE_FILE ||
    join(process.env.RUNNER_TEMP || tmpdir(), 'upload-keystore.jks');
  mkdirSync(dirname(storeFile), { recursive: true });
  const keystoreBytes = Buffer.from(base64, 'base64');
  writeFileSync(storeFile, keystoreBytes);

  try {
    execFileSync(
      'keytool',
      ['-list', '-keystore', storeFile, '-storepass', storePassword, '-alias', alias],
      { stdio: 'ignore' },
    );
  } catch {
    console.error(
      '无法读取签名密钥，请检查 ANDROID_KEY_BASE64、ANDROID_KEYSTORE_PASSWORD 与 ANDROID_KEY_ALIAS',
    );
    process.exit(1);
  }
  // JKS 文件以 FEEDFEED 开头；其余（PKCS12）不支持独立密钥口令，统一使用存储口令
  const isJks =
    keystoreBytes[0] === 0xfe &&
    keystoreBytes[1] === 0xed &&
    keystoreBytes[2] === 0xfe &&
    keystoreBytes[3] === 0xed;
  if (!isJks) {
    keyPassword = storePassword;
    console.log('检测到 PKCS12 密钥库，密钥口令统一使用存储口令');
  }

  writeFileSync(
    propsPath,
    `storeFile=${storeFile}\nkeyAlias=${alias}\npassword=${storePassword}\nkeyPassword=${keyPassword}\n`,
  );

  let gradle = readFileSync(gradlePath, 'utf8');
  if (!gradle.includes('import java.io.FileInputStream')) {
    gradle = gradle.replace(
      /^import java\.util\.Properties$/m,
      'import java.io.FileInputStream\nimport java.util.Properties',
    );
  }
  if (!gradle.includes('signingConfigs')) {
    const signingConfigs = `    signingConfigs {
        create("release") {
            val keystoreFile = rootProject.file("keystore.properties")
            val keystoreProps = Properties()
            if (keystoreFile.exists()) {
                keystoreProps.load(FileInputStream(keystoreFile))
            }
            keyAlias = keystoreProps["keyAlias"] as String
            keyPassword = keystoreProps["keyPassword"] as String
            storeFile = file(keystoreProps["storeFile"] as String)
            storePassword = keystoreProps["password"] as String
        }
    }
`;
    gradle = gradle.replace(/(\n[ \t]*buildTypes[ \t]*\{)/, `\n${signingConfigs}$1`);
  }
  if (!gradle.includes('signingConfig = signingConfigs.getByName("release")')) {
    gradle = gradle.replace(
      /(getByName\("release"\)[ \t]*\{)/,
      '$1\n            signingConfig = signingConfigs.getByName("release")',
    );
  }
  writeFileSync(gradlePath, gradle);

  if (process.env.GITHUB_ENV) {
    appendFileSync(process.env.GITHUB_ENV, 'SIGNING_ENABLED=true\n');
  }
  console.log(`已配置 Android 签名：alias=${alias}, store=${storeFile}`);
  return true;
}

patchIcons();
patchSigning();

# CryptoVault

CryptoVault 是一个基于 Rust 开发的文件/目录加密工具，集成了命令行工具与桌面 GUI 应用。它支持文件加密、目录加密、解密、校验、恢复备份，并提供桌面端的拖拽式操作体验。

本项目主要包含三部分：

- `crypto-core`: 核心加密/解密库，负责密钥生成、分块加密、压缩、校验、归档和备份恢复。
- `cvault-cli`: 命令行入口，适合脚本化和终端使用。
- `cvault-gui`: 基于 Tauri + Vue 3 的桌面应用，提供图形化管理界面。

---

## 项目特点

- 文件和目录级加密
- AES-256-GCM 分块加密
- PBKDF2-HMAC-SHA256 密钥派生，迭代次数为 600,000
- 可选 Zstd 压缩，减小存储和传输体积
- 支持密码校验，避免错误密码误解密
- 自动创建 `.bak` 备份，支持失败恢复
- 支持加密归档内容列表查看与完整性校验
- CLI 与 Tauri GUI 两套交互入口

---

## 代码结构

```text
cvault-1.0/
├── Cargo.toml
├── README.md
├── crates/
│   ├── crypto-core/
│   │   ├── src/
│   │   │   ├── backup.rs
│   │   │   ├── compress.rs
│   │   │   ├── crypto.rs
│   │   │   ├── error.rs
│   │   │   ├── format.rs
│   │   │   ├── kdf.rs
│   │   │   ├── lib.rs
│   │   │   ├── progress.rs
│   │   │   ├── secure.rs
│   │   │   └── stream.rs
│   │   └── examples/
│   ├── cvault-cli/
│   │   └── src/
│   │       ├── cli.rs
│   │       ├── main.rs
│   │       ├── ui.rs
│   │       └── commands/
│   └── cvault-gui/
│       ├── src/
│       ├── src-tauri/
│       └── package.json
└── target/
```

---

## 核心能力说明

### 1. 加密

`Encryptor` 支持对单个文件加密或目录批量加密：

- 生成随机 salt
- 使用 PBKDF2 派生密钥
- 计算原文件哈希与原始大小
- 使用 AES-256-GCM 对数据分块加密
- 可选 Zstd 压缩
- 可在成功时删除源文件
- 可关闭备份创建

### 2. 解密

`Decryptor` 支持：

- 校验文件魔数和版本
- 使用盐与密码重新派生密钥
- 验证密码哈希是否匹配
- 按需解压缩到目标目录
- 处理提取模式（只解某些文件）
- 支持保留或删除原加密文件

### 3. 归档校验与恢复

- `list`：查看封装文件的基础信息，例如版本、压缩方式、原始大小、哈希
- `verify`：校验文件格式是否合法
- `recover`：扫描目录下的 `.bak` 备份文件，帮助从失败操作中恢复
- `backup`：自动在加密失败时回滚原文件，避免数据丢失

### 4. GUI 功能

桌面端界面提供：

- 加密文件
- 加密文件夹
- 解密文件
- 历史记录
- 设置
- 密码池 / 密码记忆
- 进度展示与错误反馈

---

## 运行环境

- Rust 1.70+
- Cargo
- Node.js 18+
- pnpm（GUI 部分）
- Tauri 2

---

## 快速开始

### 1. 下载并进入项目目录

```bash
git clone <repo-url>
cd cvault-1.0/workspace
```

### 2. 构建 CLI

```bash
cargo build
```

### 3. 查看命令帮助

```bash
cargo run -p cvault-cli -- --help
```

输出会包含以下命令：

- `encrypt`
- `decrypt`
- `list`
- `verify`
- `recover`

---

## CLI 使用示例

### 加密单个文件

```bash
cargo run -p cvault-cli -- encrypt ./secret.txt --password "your-password"
```

默认会生成类似：

```text
secret.txt.cvault
```

### 加密目录

```bash
cargo run -p cvault-cli -- encrypt ./data-folder --compression 3 --password "your-password"
```

### 解密文件

```bash
cargo run -p cvault-cli -- decrypt ./secret.txt.cvault --password "your-password"
```

### 查看归档信息

```bash
cargo run -p cvault-cli -- list ./secret.txt.cvault --password "your-password"
```

### 校验文件格式

```bash
cargo run -p cvault-cli -- verify ./secret.txt.cvault
```

### 恢复备份

```bash
cargo run -p cvault-cli -- recover .
```

---

## 命令参数说明

### `encrypt`

```bash
cvault encrypt <input> [--output <path>] [--delete-source] [--no-backup] [--compression <1-22>] [--exclude <glob>] [--password <value>] [--yes]
```

参数说明：

- `input`: 要加密的文件或目录路径
- `--output`: 自定义输出路径
- `--delete-source`: 加密成功后删除原文件
- `--no-backup`: 不创建备份文件
- `--compression`: 压缩级别，范围 1-22
- `--exclude`: 排除文件模式（glob）
- `--password`: 明文密码（不推荐，存在安全风险）
- `--yes`: 跳过确认提示

### `decrypt`

```bash
cvault decrypt <input> [--output <path>] [--extract <pattern>] [--keep-encrypted] [--password <value>] [--yes]
```

参数说明：

- `input`: 被加密文件路径
- `--output`: 自定义输出目录或文件名
- `--extract`: 仅提取匹配模式的内容
- `--keep-encrypted`: 解密后保留原始加密文件
- `--password`: 密码

### `list`

```bash
cvault list <input> [--password <value>]
```

### `verify`

```bash
cvault verify <input>
```

### `recover`

```bash
cvault recover <path>
```

---

## GUI 运行方式

### 安装前端依赖

```bash
cd crates/cvault-gui
pnpm install
```

### 启动开发模式

```bash
pnpm tauri dev
```

### 构建桌面应用

```bash
pnpm tauri build
```

GUI 采用 Tauri + Vue 3，可直接在桌面端执行文件/目录加密与解密，并保留密码记忆、历史记录和进度显示。

---

## 安全说明

- 推荐在交互式终端中输入密码，而不是使用命令行明文参数。
- 该项目采用密码派生与完整性校验机制，适合本地文件保护场景。
- 对于重要文件，建议保留备份并妥善保存密码。

---

## 许可证

本项目使用 MIT License。

---

## 备注

该仓库包含较多底层安全与文件处理细节，包括：

- 分块流式加密/解密
- 目录归档与打包
- 加密文件格式检查
- 失败后的回滚处理
- 客户端进度回调与状态事件

如果需要进一步扩展功能，例如更强的多用户管理、云端同步、命令行脚本模板或 Windows 安装包优化，可以在现有结构上继续开发。

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "cvault", version, about = "CryptoVault - Professional File Encryption Tool")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,

    #[arg(short = 'j', long, default_value_t = num_cpus::get(), help = "并行线程数")]
    pub threads: usize,

    #[arg(short = 'v', long, help = "详细输出")]
    pub verbose: bool,
}

#[derive(Subcommand)]
pub enum Commands {
    #[command(about = "加密文件或目录")]
    Encrypt {
        #[arg(help = "输入文件或目录路径")]
        input: String,

        #[arg(short = 'o', long, help = "输出路径")]
        output: Option<String>,

        #[arg(long, help = "加密成功后删除原文件 (需二次确认)")]
        delete_source: bool,

        #[arg(long, help = "不创建备份")]
        no_backup: bool,

        #[arg(long, default_value_t = 3, help = "压缩级别 1-22")]
        compression: u8,

        #[arg(long, help = "排除文件模式 (glob)")]
        exclude: Vec<String>,

        #[arg(long, short = 'p', help = "密码 (不推荐，建议交互式输入)")]
        password: Option<String>,

        #[arg(short = 'y', long, help = "跳过所有确认提示")]
        yes: bool,
    },

    #[command(about = "解密文件")]
    Decrypt {
        #[arg(help = "加密文件路径 (.cvault)")]
        input: String,

        #[arg(short = 'o', long, help = "输出路径")]
        output: Option<String>,

        #[arg(long, help = "只提取匹配的文件")]
        extract: Vec<String>,

        #[arg(long, help = "解密后保留加密文件")]
        keep_encrypted: bool,

        #[arg(long, short = 'p', help = "密码")]
        password: Option<String>,

        #[arg(short = 'y', long, help = "跳过所有确认提示")]
        yes: bool,
    },

    #[command(about = "列出加密归档内容")]
    List {
        #[arg(help = "加密文件路径 (.cvault)")]
        input: String,

        #[arg(long, short = 'p', help = "密码")]
        password: Option<String>,
    },

    #[command(about = "验证加密文件完整性")]
    Verify {
        #[arg(help = "加密文件路径 (.cvault)")]
        input: String,
    },

    #[command(about = "从失败操作中恢复")]
    Recover {
        #[arg(help = "工作目录路径", default_value = ".")]
        path: String,
    },
}

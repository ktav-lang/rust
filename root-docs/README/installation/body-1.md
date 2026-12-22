>>>>> lang=en
## Installation

For `to_file` migration requirements see the [changelog](CHANGELOG.md#090--2026-12-15).

```toml
[dependencies]
ktav = "0.9.0"
serde = { version = "1", features = ["derive"] }
```

The formatter is also available as a binary, behind an off-by-default
feature:

```sh
cargo install ktav --locked --features cli
ktav-fmt --check config.ktav
```

>>>>> lang=ru
## Установка

Новые требования `to_file` описаны в [истории изменений](CHANGELOG.ru.md#090--2026-12-15).

```toml
[dependencies]
ktav = "0.9.0"
serde = { version = "1", features = ["derive"] }
```

Форматтер доступен и как исполняемый файл — за выключенным по
умолчанию feature-флагом:

```sh
cargo install ktav --locked --features cli
ktav-fmt --check config.ktav
```

>>>>> lang=zh
## 安装

`to_file` 的迁移要求见[更新日志](CHANGELOG.zh.md#090--2026-12-15)。

```toml
[dependencies]
ktav = "0.9.0"
serde = { version = "1", features = ["derive"] }
```

格式化器也可作为二进制取用,位于一个默认关闭的 feature 之后:

```sh
cargo install ktav --locked --features cli
ktav-fmt --check config.ktav
```


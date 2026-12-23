# 发布流程说明

本文档说明从发布准备到交付的流程。先确认当前状态，再根据检查结果执行发布或等待。

```mermaid
flowchart LR
    A[Start] --> B{Ready}
    B -->|yes| C[Ship]
    B -->|no| D[Wait]
```

发布前可执行以下命令进行校验和构建：

```bash
cargo test --locked
cargo build --release --locked
```

客户端与服务端按以下时序完成请求和响应：

```mermaid
sequenceDiagram
    participant Client
    participant Server
    Client->>Server: Request
    Server-->>Client: Response
```

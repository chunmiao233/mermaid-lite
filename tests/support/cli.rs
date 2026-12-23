<<<END>>>
<<<FILE path="tests/fixtures/docs/README.md">>>
# Release flow

Run the diagrams below.

```mermaid
flowchart LR
    A[Start] --> B{Ready}
    B -->|yes| C[Ship]
    B -->|no| D[Wait]
```

```bash
echo ok
```

```mermaid
sequenceDiagram
    participant Client
    participant Server
    Client->>Server: Request
    Server-->>Client: Response
```

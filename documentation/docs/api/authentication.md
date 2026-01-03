# Authentication

EventIndex uses session-based authentication with Ed25519 signatures for API requests.

## Authentication Flow

```mermaid
sequenceDiagram
    participant C as Client
    participant GW as API Gateway
    participant KS as Key Store

    C->>GW: POST /auth/login (credentials)
    GW->>KS: Verify credentials
    KS-->>GW: Valid
    GW->>GW: Create session
    GW-->>C: Session token + expiry

    C->>GW: GET /api/... (with token)
    GW->>GW: Validate session
    GW-->>C: Response
```

## API Key Authentication

### Obtaining API Keys

API keys are provisioned by the system administrator. Each key consists of:

- **API Key ID** - Public identifier
- **API Secret** - Private key (Ed25519)

!!! warning "Security"
    Store your API secret securely. Never expose it in client-side code or version control.

### Request Signing

Sign each request using Ed25519:

1. Create a signature payload:
```
{timestamp}.{method}.{path}.{body_hash}
```

2. Sign the payload with your API secret

3. Include headers in the request:

```http
GET /api/v1/portfolio/hedger-001
X-API-Key: your-api-key-id
X-Timestamp: 1704067200
X-Signature: base64-encoded-signature
```

### Python Example

```python
import base64
import hashlib
import time
import requests
from nacl.signing import SigningKey

API_KEY_ID = "your-api-key-id"
API_SECRET = bytes.fromhex("your-api-secret-hex")

def sign_request(method, path, body=""):
    timestamp = str(int(time.time()))
    body_hash = hashlib.sha256(body.encode()).hexdigest()
    payload = f"{timestamp}.{method}.{path}.{body_hash}"

    signing_key = SigningKey(API_SECRET)
    signature = signing_key.sign(payload.encode()).signature

    return {
        "X-API-Key": API_KEY_ID,
        "X-Timestamp": timestamp,
        "X-Signature": base64.b64encode(signature).decode()
    }

# Make authenticated request
headers = sign_request("GET", "/api/v1/portfolio/hedger-001")
response = requests.get(
    "http://localhost:8080/api/v1/portfolio/hedger-001",
    headers=headers
)
```

### JavaScript Example

```javascript
import nacl from 'tweetnacl';
import { encode as base64Encode } from 'base64-arraybuffer';

const API_KEY_ID = 'your-api-key-id';
const API_SECRET = new Uint8Array(/* your secret bytes */);

async function signRequest(method, path, body = '') {
  const timestamp = Math.floor(Date.now() / 1000).toString();
  const bodyHash = await crypto.subtle.digest(
    'SHA-256',
    new TextEncoder().encode(body)
  );
  const bodyHashHex = Array.from(new Uint8Array(bodyHash))
    .map(b => b.toString(16).padStart(2, '0'))
    .join('');

  const payload = `${timestamp}.${method}.${path}.${bodyHashHex}`;
  const signature = nacl.sign.detached(
    new TextEncoder().encode(payload),
    API_SECRET
  );

  return {
    'X-API-Key': API_KEY_ID,
    'X-Timestamp': timestamp,
    'X-Signature': base64Encode(signature)
  };
}

// Make authenticated request
const headers = await signRequest('GET', '/api/v1/portfolio/hedger-001');
const response = await fetch(
  'http://localhost:8080/api/v1/portfolio/hedger-001',
  { headers }
);
```

### Rust Example

```rust
use ed25519_dalek::{SigningKey, Signer};
use sha2::{Sha256, Digest};
use base64::Engine;

fn sign_request(
    secret: &[u8; 32],
    method: &str,
    path: &str,
    body: &str
) -> (String, String) {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        .to_string();

    let body_hash = hex::encode(Sha256::digest(body.as_bytes()));
    let payload = format!("{}.{}.{}.{}", timestamp, method, path, body_hash);

    let signing_key = SigningKey::from_bytes(secret);
    let signature = signing_key.sign(payload.as_bytes());
    let sig_b64 = base64::engine::general_purpose::STANDARD
        .encode(signature.to_bytes());

    (timestamp, sig_b64)
}
```

## Session Authentication

For browser-based clients, use session cookies:

### Login

```http
POST /auth/login
Content-Type: application/json

{
  "username": "trader@example.com",
  "password": "secure-password"
}
```

**Response:**

```json
{
  "session_token": "sess_abc123...",
  "expires_at": "2024-07-01T20:00:00Z",
  "hedger_id": "hedger-001",
  "permissions": ["read", "trade"]
}
```

### Using Session Token

Include the token in subsequent requests:

```http
GET /api/v1/portfolio/hedger-001
Authorization: Bearer sess_abc123...
```

Or via cookie:

```http
GET /api/v1/portfolio/hedger-001
Cookie: session=sess_abc123...
```

### Logout

```http
POST /auth/logout
Authorization: Bearer sess_abc123...
```

### Refresh Session

```http
POST /auth/refresh
Authorization: Bearer sess_abc123...
```

**Response:**

```json
{
  "session_token": "sess_xyz789...",
  "expires_at": "2024-07-01T21:00:00Z"
}
```

## Permissions

Users have role-based permissions:

| Permission | Description |
|------------|-------------|
| `read` | View portfolio and market data |
| `trade` | Submit and cancel orders |
| `admin` | Manage users and configuration |
| `compliance` | Override compliance limits |

### Check Permissions

```http
GET /auth/permissions
Authorization: Bearer sess_abc123...
```

**Response:**

```json
{
  "hedger_id": "hedger-001",
  "permissions": ["read", "trade"],
  "roles": ["trader"]
}
```

## Security Best Practices

### Request Signing

1. **Timestamp validation** - Requests older than 5 minutes are rejected
2. **Replay protection** - Each signature is single-use
3. **HTTPS only** - Always use TLS in production

### Key Management

1. **Rotate keys regularly** - Recommended every 90 days
2. **Use separate keys** - Different keys for production/staging
3. **Minimal permissions** - Grant only required permissions

### Session Security

1. **Short expiry** - 8 hours default, configurable
2. **Secure cookies** - HttpOnly, Secure, SameSite=Strict
3. **Logout on inactivity** - Automatic after 30 minutes

## Error Responses

### 401 Unauthorized

```json
{
  "error": {
    "code": "UNAUTHORIZED",
    "message": "Invalid or expired session"
  }
}
```

### 403 Forbidden

```json
{
  "error": {
    "code": "FORBIDDEN",
    "message": "Insufficient permissions",
    "details": {
      "required": "trade",
      "has": ["read"]
    }
  }
}
```

### Signature Errors

```json
{
  "error": {
    "code": "INVALID_SIGNATURE",
    "message": "Request signature verification failed",
    "details": {
      "reason": "timestamp_expired"
    }
  }
}
```

## Rate Limiting

Authentication endpoints have stricter rate limits:

| Endpoint | Limit |
|----------|-------|
| `/auth/login` | 5 per minute |
| `/auth/refresh` | 10 per minute |
| Signed requests | 1000 per minute |

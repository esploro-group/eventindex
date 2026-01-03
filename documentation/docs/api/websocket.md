# WebSocket API

Real-time updates via WebSocket connections.

**Endpoint:** `ws://localhost:8080/ws`

## Connection

### Establishing Connection

```javascript
const ws = new WebSocket('ws://localhost:8080/ws');

ws.onopen = () => {
  console.log('Connected to EventIndex');
  // Authenticate after connection
  ws.send(JSON.stringify({
    type: 'auth',
    token: 'your-api-token'
  }));
};

ws.onmessage = (event) => {
  const message = JSON.parse(event.data);
  console.log('Received:', message);
};

ws.onerror = (error) => {
  console.error('WebSocket error:', error);
};

ws.onclose = () => {
  console.log('Disconnected');
};
```

### Authentication

After connecting, authenticate with your API token:

```json
{
  "type": "auth",
  "token": "your-api-token"
}
```

**Response:**

```json
{
  "type": "auth_result",
  "success": true,
  "hedger_id": "hedger-001"
}
```

## Subscriptions

### Subscribe to Channel

```json
{
  "type": "subscribe",
  "channel": "book:temp-nyc-july"
}
```

**Response:**

```json
{
  "type": "subscribed",
  "channel": "book:temp-nyc-july"
}
```

### Unsubscribe from Channel

```json
{
  "type": "unsubscribe",
  "channel": "book:temp-nyc-july"
}
```

### Available Channels

| Channel | Format | Description |
|---------|--------|-------------|
| `book:{surface_id}` | `book:temp-nyc-july` | Order book updates |
| `trades:{surface_id}` | `trades:temp-nyc-july` | Trade executions |
| `prices:{surface_id}` | `prices:temp-nyc-july` | Last trade prices |
| `portfolio:{hedger_id}` | `portfolio:hedger-001` | Position/order updates |
| `resolution:{surface_id}` | `resolution:temp-nyc-july` | Resolution events |

## Message Types

### Order Book Updates

Received after subscribing to `book:{surface_id}`:

```json
{
  "type": "book_update",
  "channel": "book:temp-nyc-july",
  "timestamp": "2024-07-01T12:00:00.123Z",
  "data": {
    "interval": {"lower": 25, "upper": 30},
    "bids": [
      {"price": 0.46, "quantity": 100},
      {"price": 0.45, "quantity": 200}
    ],
    "asks": [
      {"price": 0.48, "quantity": 150},
      {"price": 0.49, "quantity": 100}
    ]
  }
}
```

### Trade Updates

Received after subscribing to `trades:{surface_id}`:

```json
{
  "type": "trade",
  "channel": "trades:temp-nyc-july",
  "timestamp": "2024-07-01T12:00:01.456Z",
  "data": {
    "trade_id": "trd-123456",
    "interval": {"lower": 25, "upper": 30},
    "price": 0.47,
    "quantity": 50,
    "side": "buy"
  }
}
```

### Price Updates

Received after subscribing to `prices:{surface_id}`:

```json
{
  "type": "price",
  "channel": "prices:temp-nyc-july",
  "timestamp": "2024-07-01T12:00:01.456Z",
  "data": {
    "interval": {"lower": 25, "upper": 30},
    "last": 0.47,
    "bid": 0.46,
    "ask": 0.48,
    "change_24h": 0.02,
    "volume_24h": 5000
  }
}
```

### Portfolio Updates

Received after subscribing to `portfolio:{hedger_id}`:

#### Order Update

```json
{
  "type": "order_update",
  "channel": "portfolio:hedger-001",
  "timestamp": "2024-07-01T12:00:01.789Z",
  "data": {
    "order_id": "ord-abc123",
    "status": "filled",
    "filled_quantity": 50,
    "remaining_quantity": 0,
    "avg_fill_price": 0.47
  }
}
```

#### Position Update

```json
{
  "type": "position_update",
  "channel": "portfolio:hedger-001",
  "timestamp": "2024-07-01T12:00:01.789Z",
  "data": {
    "position_id": "pos-123",
    "surface_id": "temp-nyc-july",
    "interval": {"lower": 25, "upper": 30},
    "quantity": 100,
    "avg_entry_price": 0.46,
    "current_price": 0.47,
    "unrealized_pnl": 1.00
  }
}
```

#### Balance Update

```json
{
  "type": "balance_update",
  "channel": "portfolio:hedger-001",
  "timestamp": "2024-07-01T12:00:01.789Z",
  "data": {
    "cash_balance": 99953.00,
    "margin_used": 15047.00,
    "margin_available": 84906.00
  }
}
```

### Resolution Updates

Received after subscribing to `resolution:{surface_id}`:

```json
{
  "type": "resolution_update",
  "channel": "resolution:temp-nyc-july",
  "timestamp": "2024-07-04T23:59:59.000Z",
  "data": {
    "status": "proposed",
    "outcome": {"lower": 25, "upper": 30},
    "confidence": 0.92,
    "dispute_window_ends": "2024-07-05T23:59:59Z"
  }
}
```

## Heartbeat

The server sends periodic heartbeat messages:

```json
{
  "type": "heartbeat",
  "timestamp": "2024-07-01T12:00:00.000Z"
}
```

Clients should respond with:

```json
{
  "type": "pong"
}
```

If no pong is received within 30 seconds, the connection may be closed.

## Error Messages

```json
{
  "type": "error",
  "code": "SUBSCRIPTION_FAILED",
  "message": "Invalid channel format",
  "details": {
    "channel": "invalid-channel"
  }
}
```

**Error Codes:**

| Code | Description |
|------|-------------|
| `AUTH_FAILED` | Invalid or expired token |
| `SUBSCRIPTION_FAILED` | Failed to subscribe to channel |
| `INVALID_MESSAGE` | Malformed message |
| `RATE_LIMITED` | Too many messages |
| `UNAUTHORIZED` | Not authorized for channel |

## Rate Limits

| Limit | Value |
|-------|-------|
| Connections per IP | 10 |
| Messages per second | 100 |
| Subscriptions per connection | 50 |

## Reconnection

On disconnect, implement exponential backoff:

```javascript
let reconnectDelay = 1000;
const maxDelay = 30000;

function reconnect() {
  setTimeout(() => {
    const ws = new WebSocket('ws://localhost:8080/ws');
    ws.onopen = () => {
      reconnectDelay = 1000; // Reset on success
      // Re-authenticate and resubscribe
    };
    ws.onerror = () => {
      reconnectDelay = Math.min(reconnectDelay * 2, maxDelay);
      reconnect();
    };
  }, reconnectDelay);
}
```

## Example: Full Client

```javascript
class EventIndexClient {
  constructor(url, token) {
    this.url = url;
    this.token = token;
    this.ws = null;
    this.subscriptions = new Set();
    this.handlers = new Map();
  }

  connect() {
    return new Promise((resolve, reject) => {
      this.ws = new WebSocket(this.url);

      this.ws.onopen = () => {
        this.authenticate().then(resolve).catch(reject);
      };

      this.ws.onmessage = (event) => {
        this.handleMessage(JSON.parse(event.data));
      };

      this.ws.onerror = reject;
    });
  }

  authenticate() {
    return new Promise((resolve, reject) => {
      this.send({ type: 'auth', token: this.token });
      this.once('auth_result', (msg) => {
        if (msg.success) resolve();
        else reject(new Error('Authentication failed'));
      });
    });
  }

  subscribe(channel, handler) {
    this.subscriptions.add(channel);
    this.handlers.set(channel, handler);
    this.send({ type: 'subscribe', channel });
  }

  send(message) {
    this.ws.send(JSON.stringify(message));
  }

  handleMessage(message) {
    const handler = this.handlers.get(message.channel);
    if (handler) handler(message);
  }

  once(type, handler) {
    const wrapper = (event) => {
      const msg = JSON.parse(event.data);
      if (msg.type === type) {
        this.ws.removeEventListener('message', wrapper);
        handler(msg);
      }
    };
    this.ws.addEventListener('message', wrapper);
  }
}

// Usage
const client = new EventIndexClient('ws://localhost:8080/ws', 'token');
await client.connect();
client.subscribe('trades:temp-nyc-july', (trade) => {
  console.log('Trade:', trade.data);
});
```

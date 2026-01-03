# API Examples

Practical examples for common operations using curl, Python, and JavaScript.

## Quick Reference

| Operation | Endpoint | Method |
|-----------|----------|--------|
| List surfaces | `/api/v1/surfaces` | GET |
| Get market data | `/api/v1/surfaces/:id/market` | GET |
| Submit order | `/api/v1/portfolio/:id/orders` | POST |
| Cancel order | `/api/v1/portfolio/:id/orders/:oid` | DELETE |
| Get positions | `/api/v1/portfolio/:id/positions` | GET |
| Get probability | `/api/v1/analytics/probability/:id` | GET |

## curl Examples

### Health Check

```bash
curl http://localhost:8080/health
```

### List Surfaces

```bash
curl http://localhost:8080/api/v1/surfaces
```

### Get Market Data

```bash
curl http://localhost:8080/api/v1/surfaces/temp-nyc-july/market
```

### Submit Limit Order

```bash
curl -X POST http://localhost:8080/api/v1/portfolio/hedger-001/orders \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer your-token" \
  -d '{
    "surface_id": "temp-nyc-july",
    "side": "buy",
    "order_type": "limit",
    "price": 0.46,
    "quantity": 50,
    "interval": {"lower": 25, "upper": 30},
    "time_in_force": "gtc"
  }'
```

### Submit Market Order

```bash
curl -X POST http://localhost:8080/api/v1/portfolio/hedger-001/orders \
  -H "Content-Type: application/json" \
  -H "Authorization: Bearer your-token" \
  -d '{
    "surface_id": "temp-nyc-july",
    "side": "buy",
    "order_type": "market",
    "quantity": 50,
    "interval": {"lower": 25, "upper": 30}
  }'
```

### Cancel Order

```bash
curl -X DELETE http://localhost:8080/api/v1/portfolio/hedger-001/orders/ord-abc123 \
  -H "Authorization: Bearer your-token"
```

### Get Positions

```bash
curl http://localhost:8080/api/v1/portfolio/hedger-001/positions \
  -H "Authorization: Bearer your-token"
```

### Get Analytics

```bash
# Probability curve
curl http://localhost:8080/api/v1/analytics/probability/temp-nyc-july

# VWAP
curl "http://localhost:8080/api/v1/analytics/prices/temp-nyc-july/vwap?from=2024-07-01T00:00:00Z"

# Heatmap
curl http://localhost:8080/api/v1/analytics/heatmap/temp-nyc-july
```

## Python Examples

### Complete Trading Client

```python
import requests
from dataclasses import dataclass
from typing import Optional, List, Dict
import json

@dataclass
class Order:
    surface_id: str
    side: str  # 'buy' or 'sell'
    order_type: str  # 'limit' or 'market'
    quantity: int
    interval: Dict[str, int]
    price: Optional[float] = None
    time_in_force: str = 'gtc'

class EventIndexClient:
    def __init__(self, base_url: str, token: str):
        self.base_url = base_url.rstrip('/')
        self.session = requests.Session()
        self.session.headers['Authorization'] = f'Bearer {token}'
        self.session.headers['Content-Type'] = 'application/json'

    def health(self) -> dict:
        """Check service health."""
        resp = self.session.get(f'{self.base_url}/health')
        resp.raise_for_status()
        return resp.json()

    def list_surfaces(self, status: str = None) -> List[dict]:
        """List available trading surfaces."""
        params = {'status': status} if status else {}
        resp = self.session.get(f'{self.base_url}/api/v1/surfaces', params=params)
        resp.raise_for_status()
        return resp.json()['surfaces']

    def get_market_data(self, surface_id: str) -> dict:
        """Get current market data for a surface."""
        resp = self.session.get(f'{self.base_url}/api/v1/surfaces/{surface_id}/market')
        resp.raise_for_status()
        return resp.json()

    def submit_order(self, hedger_id: str, order: Order) -> dict:
        """Submit a new order."""
        payload = {
            'surface_id': order.surface_id,
            'side': order.side,
            'order_type': order.order_type,
            'quantity': order.quantity,
            'interval': order.interval,
            'time_in_force': order.time_in_force,
        }
        if order.price is not None:
            payload['price'] = order.price

        resp = self.session.post(
            f'{self.base_url}/api/v1/portfolio/{hedger_id}/orders',
            json=payload
        )
        resp.raise_for_status()
        return resp.json()

    def cancel_order(self, hedger_id: str, order_id: str) -> dict:
        """Cancel an open order."""
        resp = self.session.delete(
            f'{self.base_url}/api/v1/portfolio/{hedger_id}/orders/{order_id}'
        )
        resp.raise_for_status()
        return resp.json()

    def get_positions(self, hedger_id: str, surface_id: str = None) -> List[dict]:
        """Get positions for a hedger."""
        params = {'surface_id': surface_id} if surface_id else {}
        resp = self.session.get(
            f'{self.base_url}/api/v1/portfolio/{hedger_id}/positions',
            params=params
        )
        resp.raise_for_status()
        return resp.json()['positions']

    def get_portfolio_summary(self, hedger_id: str) -> dict:
        """Get portfolio summary."""
        resp = self.session.get(
            f'{self.base_url}/api/v1/portfolio/{hedger_id}/summary'
        )
        resp.raise_for_status()
        return resp.json()

    def get_probability(self, surface_id: str) -> dict:
        """Get probability curve for a surface."""
        resp = self.session.get(
            f'{self.base_url}/api/v1/analytics/probability/{surface_id}'
        )
        resp.raise_for_status()
        return resp.json()


# Usage example
if __name__ == '__main__':
    client = EventIndexClient('http://localhost:8080', 'your-token')

    # Check health
    print('Health:', client.health())

    # List surfaces
    surfaces = client.list_surfaces(status='active')
    print(f'Found {len(surfaces)} active surfaces')

    if surfaces:
        surface = surfaces[0]
        print(f"Trading on: {surface['name']}")

        # Get market data
        market = client.get_market_data(surface['id'])
        print(f"Best bid: {market['intervals'][0]['best_bid']}")

        # Submit order
        order = Order(
            surface_id=surface['id'],
            side='buy',
            order_type='limit',
            price=0.46,
            quantity=50,
            interval={'lower': 25, 'upper': 30}
        )
        result = client.submit_order('hedger-001', order)
        print(f"Order submitted: {result['order_id']}")

        # Check positions
        positions = client.get_positions('hedger-001')
        print(f"Open positions: {len(positions)}")
```

### WebSocket Client

```python
import asyncio
import json
import websockets

async def subscribe_to_trades():
    uri = "ws://localhost:8080/ws"

    async with websockets.connect(uri) as ws:
        # Authenticate
        await ws.send(json.dumps({
            "type": "auth",
            "token": "your-token"
        }))

        auth_result = json.loads(await ws.recv())
        if not auth_result.get("success"):
            raise Exception("Authentication failed")

        # Subscribe to trades
        await ws.send(json.dumps({
            "type": "subscribe",
            "channel": "trades:temp-nyc-july"
        }))

        # Process messages
        async for message in ws:
            data = json.loads(message)
            if data["type"] == "trade":
                trade = data["data"]
                print(f"Trade: {trade['quantity']} @ {trade['price']}")

asyncio.run(subscribe_to_trades())
```

## JavaScript/TypeScript Examples

### REST Client

```typescript
interface Order {
  surface_id: string;
  side: 'buy' | 'sell';
  order_type: 'limit' | 'market';
  quantity: number;
  interval: { lower: number; upper: number };
  price?: number;
  time_in_force?: 'gtc' | 'ioc' | 'fok';
}

class EventIndexClient {
  private baseUrl: string;
  private token: string;

  constructor(baseUrl: string, token: string) {
    this.baseUrl = baseUrl.replace(/\/$/, '');
    this.token = token;
  }

  private async request<T>(
    method: string,
    path: string,
    body?: object
  ): Promise<T> {
    const response = await fetch(`${this.baseUrl}${path}`, {
      method,
      headers: {
        'Authorization': `Bearer ${this.token}`,
        'Content-Type': 'application/json',
      },
      body: body ? JSON.stringify(body) : undefined,
    });

    if (!response.ok) {
      const error = await response.json();
      throw new Error(error.error?.message || 'Request failed');
    }

    return response.json();
  }

  async health(): Promise<{ status: string; version: string }> {
    return this.request('GET', '/health');
  }

  async listSurfaces(): Promise<{ surfaces: any[] }> {
    return this.request('GET', '/api/v1/surfaces');
  }

  async getMarketData(surfaceId: string): Promise<any> {
    return this.request('GET', `/api/v1/surfaces/${surfaceId}/market`);
  }

  async submitOrder(hedgerId: string, order: Order): Promise<any> {
    return this.request(
      'POST',
      `/api/v1/portfolio/${hedgerId}/orders`,
      order
    );
  }

  async cancelOrder(hedgerId: string, orderId: string): Promise<any> {
    return this.request(
      'DELETE',
      `/api/v1/portfolio/${hedgerId}/orders/${orderId}`
    );
  }

  async getPositions(hedgerId: string): Promise<{ positions: any[] }> {
    return this.request('GET', `/api/v1/portfolio/${hedgerId}/positions`);
  }
}

// Usage
const client = new EventIndexClient('http://localhost:8080', 'your-token');

async function main() {
  const health = await client.health();
  console.log('Health:', health);

  const { surfaces } = await client.listSurfaces();
  console.log(`Found ${surfaces.length} surfaces`);

  if (surfaces.length > 0) {
    const order: Order = {
      surface_id: surfaces[0].id,
      side: 'buy',
      order_type: 'limit',
      price: 0.46,
      quantity: 50,
      interval: { lower: 25, upper: 30 },
    };

    const result = await client.submitOrder('hedger-001', order);
    console.log('Order submitted:', result.order_id);
  }
}

main().catch(console.error);
```

### WebSocket Client

```typescript
class EventIndexWebSocket {
  private ws: WebSocket | null = null;
  private token: string;
  private handlers: Map<string, (data: any) => void> = new Map();

  constructor(private url: string, token: string) {
    this.token = token;
  }

  connect(): Promise<void> {
    return new Promise((resolve, reject) => {
      this.ws = new WebSocket(this.url);

      this.ws.onopen = () => {
        this.authenticate().then(resolve).catch(reject);
      };

      this.ws.onmessage = (event) => {
        const message = JSON.parse(event.data);
        const handler = this.handlers.get(message.channel);
        if (handler) {
          handler(message.data);
        }
      };

      this.ws.onerror = () => reject(new Error('WebSocket error'));
    });
  }

  private authenticate(): Promise<void> {
    return new Promise((resolve, reject) => {
      this.send({ type: 'auth', token: this.token });

      const handler = (event: MessageEvent) => {
        const message = JSON.parse(event.data);
        if (message.type === 'auth_result') {
          this.ws?.removeEventListener('message', handler);
          message.success ? resolve() : reject(new Error('Auth failed'));
        }
      };

      this.ws?.addEventListener('message', handler);
    });
  }

  subscribe(channel: string, handler: (data: any) => void): void {
    this.handlers.set(channel, handler);
    this.send({ type: 'subscribe', channel });
  }

  unsubscribe(channel: string): void {
    this.handlers.delete(channel);
    this.send({ type: 'unsubscribe', channel });
  }

  private send(message: object): void {
    this.ws?.send(JSON.stringify(message));
  }

  close(): void {
    this.ws?.close();
  }
}

// Usage
const wsClient = new EventIndexWebSocket('ws://localhost:8080/ws', 'token');

await wsClient.connect();

wsClient.subscribe('trades:temp-nyc-july', (trade) => {
  console.log(`Trade: ${trade.quantity} @ ${trade.price}`);
});

wsClient.subscribe('portfolio:hedger-001', (update) => {
  console.log('Portfolio update:', update);
});
```

## Error Handling

### Python

```python
from requests.exceptions import HTTPError

try:
    result = client.submit_order('hedger-001', order)
except HTTPError as e:
    error = e.response.json()
    if error['error']['code'] == 'COMPLIANCE_REJECTED':
        print(f"Order rejected: {error['error']['message']}")
    else:
        raise
```

### JavaScript

```typescript
try {
  const result = await client.submitOrder('hedger-001', order);
} catch (error) {
  if (error.message.includes('COMPLIANCE_REJECTED')) {
    console.log('Order rejected by compliance');
  } else {
    throw error;
  }
}
```

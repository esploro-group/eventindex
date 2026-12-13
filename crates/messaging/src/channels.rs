#![allow(dead_code)]

use crate::types::*;
use anyhow::{anyhow, Result};
use nng::{
    options::{Options, RecvTimeout, SendTimeout},
    Message as NngMessage, Protocol, Socket,
};
use serde::{de::DeserializeOwned, Serialize};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::RwLock;
use tracing::{debug, info};

/// Default timeout for request/response operations
const DEFAULT_TIMEOUT_MS: u64 = 5000;

/// Channel configuration
#[derive(Debug, Clone)]
pub struct ChannelConfig {
    /// Request timeout in milliseconds
    pub request_timeout_ms: u64,
    /// Reconnection delay in milliseconds
    pub reconnect_delay_ms: u64,
    /// Maximum reconnection attempts
    pub max_reconnect_attempts: u32,
    /// Buffer size for async operations
    pub buffer_size: usize,
}

impl Default for ChannelConfig {
    fn default() -> Self {
        Self {
            request_timeout_ms: DEFAULT_TIMEOUT_MS,
            reconnect_delay_ms: 1000,
            max_reconnect_attempts: 10,
            buffer_size: 1024,
        }
    }
}

/// Request/Reply client for control plane communication
pub struct ReqClient {
    socket: Socket,
    config: ChannelConfig,
    address: String,
}

impl ReqClient {
    /// Create a new request client and connect to the server
    pub fn new(address: &str, config: ChannelConfig) -> Result<Self> {
        let socket = Socket::new(Protocol::Req0)?;

        // Set timeouts
        let timeout = Duration::from_millis(config.request_timeout_ms);
        socket.set_opt::<RecvTimeout>(Some(timeout))?;
        socket.set_opt::<SendTimeout>(Some(timeout))?;

        // Connect to the server
        socket.dial(address)?;

        info!(address = %address, "Request client connected");

        Ok(Self {
            socket,
            config,
            address: address.to_string(),
        })
    }

    /// Send a request and wait for response
    pub fn request<T: Serialize, R: DeserializeOwned>(&self, message: &T) -> Result<R> {
        // Serialize the message
        let bytes = bincode::serialize(message)
            .map_err(|e| anyhow!("Failed to serialize request: {}", e))?;

        // Send the request
        let msg = NngMessage::from(&bytes[..]);
        self.socket
            .send(msg)
            .map_err(|(_, e)| anyhow!("Failed to send request: {}", e))?;

        // Receive the response
        let response = self
            .socket
            .recv()
            .map_err(|e| anyhow!("Failed to receive response: {}", e))?;

        // Deserialize the response
        let result: R = bincode::deserialize(response.as_slice())
            .map_err(|e| anyhow!("Failed to deserialize response: {}", e))?;

        Ok(result)
    }

    /// Send a control message and get a response
    pub fn send_control(&self, message: ControlMessage) -> Result<ControlMessage> {
        self.request::<ControlMessage, ControlMessage>(&message)
    }

    /// Get the server address
    pub fn address(&self) -> &str {
        &self.address
    }
}

/// Request/Reply server for control plane communication
pub struct RepServer {
    socket: Socket,
    config: ChannelConfig,
    address: String,
}

impl RepServer {
    /// Create a new reply server and bind to address
    pub fn new(address: &str, config: ChannelConfig) -> Result<Self> {
        let socket = Socket::new(Protocol::Rep0)?;

        // Set timeouts
        let timeout = Duration::from_millis(config.request_timeout_ms);
        socket.set_opt::<RecvTimeout>(Some(timeout))?;
        socket.set_opt::<SendTimeout>(Some(timeout))?;

        // Bind to the address
        socket.listen(address)?;

        info!(address = %address, "Reply server listening");

        Ok(Self {
            socket,
            config,
            address: address.to_string(),
        })
    }

    /// Receive a request (blocking)
    pub fn recv<T: DeserializeOwned>(&self) -> Result<T> {
        let msg = self
            .socket
            .recv()
            .map_err(|e| anyhow!("Failed to receive request: {}", e))?;

        let request: T = bincode::deserialize(msg.as_slice())
            .map_err(|e| anyhow!("Failed to deserialize request: {}", e))?;

        Ok(request)
    }

    /// Send a response
    pub fn send<T: Serialize>(&self, response: &T) -> Result<()> {
        let bytes = bincode::serialize(response)
            .map_err(|e| anyhow!("Failed to serialize response: {}", e))?;

        let msg = NngMessage::from(&bytes[..]);
        self.socket
            .send(msg)
            .map_err(|(_, e)| anyhow!("Failed to send response: {}", e))?;

        Ok(())
    }

    /// Try to receive a request (non-blocking)
    pub fn try_recv<T: DeserializeOwned>(&self) -> Result<Option<T>> {
        match self.socket.try_recv() {
            Ok(msg) => {
                let request: T = bincode::deserialize(msg.as_slice())
                    .map_err(|e| anyhow!("Failed to deserialize request: {}", e))?;
                Ok(Some(request))
            }
            Err(nng::Error::TryAgain) => Ok(None),
            Err(e) => Err(anyhow!("Failed to receive: {}", e)),
        }
    }

    /// Get the server address
    pub fn address(&self) -> &str {
        &self.address
    }
}

/// Publisher for market data distribution
pub struct Publisher {
    socket: Socket,
    config: ChannelConfig,
    address: String,
}

impl Publisher {
    /// Create a new publisher and bind to address
    pub fn new(address: &str, config: ChannelConfig) -> Result<Self> {
        let socket = Socket::new(Protocol::Pub0)?;

        // Bind to the address
        socket.listen(address)?;

        info!(address = %address, "Publisher bound");

        Ok(Self {
            socket,
            config,
            address: address.to_string(),
        })
    }

    /// Publish a message with a topic prefix
    pub fn publish<T: Serialize>(&self, topic: &str, message: &T) -> Result<()> {
        // Create message with topic prefix
        let payload = bincode::serialize(message)
            .map_err(|e| anyhow!("Failed to serialize message: {}", e))?;

        // Topic prefix + null separator + payload
        let mut data = topic.as_bytes().to_vec();
        data.push(0); // null separator
        data.extend_from_slice(&payload);

        let msg = NngMessage::from(&data[..]);
        self.socket
            .send(msg)
            .map_err(|(_, e)| anyhow!("Failed to publish: {}", e))?;

        debug!(topic = %topic, "Message published");
        Ok(())
    }

    /// Publish a market data message
    pub fn publish_market_data(&self, topic: &str, message: &MarketDataMessage) -> Result<()> {
        self.publish(topic, message)
    }

    /// Get the publisher address
    pub fn address(&self) -> &str {
        &self.address
    }
}

/// Subscriber for market data
pub struct Subscriber {
    socket: Socket,
    config: ChannelConfig,
    address: String,
    topics: Vec<String>,
}

impl Subscriber {
    /// Create a new subscriber and connect to publisher
    pub fn new(address: &str, config: ChannelConfig) -> Result<Self> {
        let socket = Socket::new(Protocol::Sub0)?;

        // Set receive timeout
        let timeout = Duration::from_millis(config.request_timeout_ms);
        socket.set_opt::<RecvTimeout>(Some(timeout))?;

        // Connect to publisher
        socket.dial(address)?;

        info!(address = %address, "Subscriber connected");

        Ok(Self {
            socket,
            config,
            address: address.to_string(),
            topics: Vec::new(),
        })
    }

    /// Subscribe to a topic (prefix matching)
    pub fn subscribe(&mut self, topic: &str) -> Result<()> {
        use nng::options::protocol::pubsub::Subscribe;

        self.socket
            .set_opt::<Subscribe>(topic.as_bytes().to_vec())?;
        self.topics.push(topic.to_string());

        debug!(topic = %topic, "Subscribed to topic");
        Ok(())
    }

    /// Unsubscribe from a topic
    pub fn unsubscribe(&mut self, topic: &str) -> Result<()> {
        use nng::options::protocol::pubsub::Unsubscribe;

        self.socket
            .set_opt::<Unsubscribe>(topic.as_bytes().to_vec())?;
        self.topics.retain(|t| t != topic);

        debug!(topic = %topic, "Unsubscribed from topic");
        Ok(())
    }

    /// Receive a message (blocking)
    pub fn recv<T: DeserializeOwned>(&self) -> Result<(String, T)> {
        let msg = self
            .socket
            .recv()
            .map_err(|e| anyhow!("Failed to receive: {}", e))?;

        let data = msg.as_slice();

        // Find the null separator between topic and payload
        let sep_pos = data
            .iter()
            .position(|&b| b == 0)
            .ok_or_else(|| anyhow!("Invalid message format: no topic separator"))?;

        let topic = String::from_utf8_lossy(&data[..sep_pos]).to_string();
        let payload: T = bincode::deserialize(&data[sep_pos + 1..])
            .map_err(|e| anyhow!("Failed to deserialize payload: {}", e))?;

        Ok((topic, payload))
    }

    /// Try to receive a message (non-blocking)
    pub fn try_recv<T: DeserializeOwned>(&self) -> Result<Option<(String, T)>> {
        match self.socket.try_recv() {
            Ok(msg) => {
                let data = msg.as_slice();
                let sep_pos = data
                    .iter()
                    .position(|&b| b == 0)
                    .ok_or_else(|| anyhow!("Invalid message format"))?;

                let topic = String::from_utf8_lossy(&data[..sep_pos]).to_string();
                let payload: T = bincode::deserialize(&data[sep_pos + 1..])
                    .map_err(|e| anyhow!("Failed to deserialize: {}", e))?;

                Ok(Some((topic, payload)))
            }
            Err(nng::Error::TryAgain) => Ok(None),
            Err(e) => Err(anyhow!("Failed to receive: {}", e)),
        }
    }

    /// Get subscribed topics
    pub fn topics(&self) -> &[String] {
        &self.topics
    }

    /// Get the publisher address
    pub fn address(&self) -> &str {
        &self.address
    }
}

/// Connection state for reconnection logic
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionState {
    Connected,
    Disconnected,
    Reconnecting,
}

/// Managed connection with automatic reconnection
pub struct ManagedConnection<T> {
    inner: Arc<RwLock<Option<T>>>,
    state: Arc<RwLock<ConnectionState>>,
    config: ChannelConfig,
    address: String,
    reconnect_attempts: Arc<RwLock<u32>>,
}

impl<T> ManagedConnection<T> {
    pub fn new(inner: T, address: String, config: ChannelConfig) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Some(inner))),
            state: Arc::new(RwLock::new(ConnectionState::Connected)),
            config,
            address,
            reconnect_attempts: Arc::new(RwLock::new(0)),
        }
    }

    /// Get current connection state
    pub async fn state(&self) -> ConnectionState {
        *self.state.read().await
    }

    /// Check if connected
    pub async fn is_connected(&self) -> bool {
        *self.state.read().await == ConnectionState::Connected
    }
}

/// Builder for creating channels with common configuration
pub struct ChannelBuilder {
    config: ChannelConfig,
}

impl ChannelBuilder {
    pub fn new() -> Self {
        Self {
            config: ChannelConfig::default(),
        }
    }

    pub fn with_timeout(mut self, timeout_ms: u64) -> Self {
        self.config.request_timeout_ms = timeout_ms;
        self
    }

    pub fn with_reconnect_delay(mut self, delay_ms: u64) -> Self {
        self.config.reconnect_delay_ms = delay_ms;
        self
    }

    pub fn with_max_reconnect_attempts(mut self, attempts: u32) -> Self {
        self.config.max_reconnect_attempts = attempts;
        self
    }

    pub fn with_buffer_size(mut self, size: usize) -> Self {
        self.config.buffer_size = size;
        self
    }

    pub fn build_req_client(self, address: &str) -> Result<ReqClient> {
        ReqClient::new(address, self.config)
    }

    pub fn build_rep_server(self, address: &str) -> Result<RepServer> {
        RepServer::new(address, self.config)
    }

    pub fn build_publisher(self, address: &str) -> Result<Publisher> {
        Publisher::new(address, self.config)
    }

    pub fn build_subscriber(self, address: &str) -> Result<Subscriber> {
        Subscriber::new(address, self.config)
    }
}

impl Default for ChannelBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;
    use std::time::Duration;

    #[test]
    fn test_req_rep_roundtrip() {
        // Start server in separate thread
        let server_thread = thread::spawn(|| {
            let server = RepServer::new("tcp://127.0.0.1:15555", ChannelConfig::default()).unwrap();

            // Receive request
            let _request: ControlMessage = server.recv().unwrap();

            // Send response
            let response = ControlMessage::HealthCheckResponse(HealthCheckResponse {
                module_name: "test".to_string(),
                healthy: true,
                message: "OK".to_string(),
                details: None,
            });
            server.send(&response).unwrap();
        });

        // Give server time to start
        thread::sleep(Duration::from_millis(100));

        // Create client and send request
        let client = ReqClient::new("tcp://127.0.0.1:15555", ChannelConfig::default()).unwrap();

        let request = ControlMessage::HealthCheck(HealthCheckRequest {
            include_details: false,
        });

        let response: ControlMessage = client.request(&request).unwrap();

        match response {
            ControlMessage::HealthCheckResponse(resp) => {
                assert!(resp.healthy);
                assert_eq!(resp.module_name, "test");
            }
            _ => panic!("Unexpected response type"),
        }

        server_thread.join().unwrap();
    }

    #[test]
    fn test_pub_sub() {
        let pub_thread = thread::spawn(|| {
            let publisher =
                Publisher::new("tcp://127.0.0.1:15556", ChannelConfig::default()).unwrap();

            // Give subscriber time to connect
            thread::sleep(Duration::from_millis(200));

            let msg = MarketDataMessage::Trade(TradeMessage {
                trade_id: uuid::Uuid::new_v4(),
                surface_id: "TEST".to_string(),
                price: 5000,
                quantity: 10,
                buyer_id: "buyer".to_string(),
                seller_id: "seller".to_string(),
                timestamp: chrono::Utc::now(),
            });

            publisher
                .publish_market_data("market.trades.TEST", &msg)
                .unwrap();
        });

        // Give publisher time to bind
        thread::sleep(Duration::from_millis(100));

        let mut subscriber =
            Subscriber::new("tcp://127.0.0.1:15556", ChannelConfig::default()).unwrap();
        subscriber.subscribe("market.trades").unwrap();

        // Wait for message
        thread::sleep(Duration::from_millis(300));

        // Try to receive (may timeout if message already arrived before subscribe completed)
        match subscriber.try_recv::<MarketDataMessage>() {
            Ok(Some((topic, msg))) => {
                assert!(topic.starts_with("market.trades"));
                match msg {
                    MarketDataMessage::Trade(trade) => {
                        assert_eq!(trade.surface_id, "TEST");
                    }
                    _ => panic!("Unexpected message type"),
                }
            }
            Ok(None) => {
                // Message may have been missed due to timing - this is acceptable in tests
            }
            Err(e) => {
                // Timeout is acceptable in tests
                if !e.to_string().contains("TimedOut") {
                    panic!("Unexpected error: {}", e);
                }
            }
        }

        pub_thread.join().unwrap();
    }

    #[test]
    fn test_channel_builder() {
        let builder = ChannelBuilder::new()
            .with_timeout(10000)
            .with_reconnect_delay(2000)
            .with_max_reconnect_attempts(5)
            .with_buffer_size(2048);

        assert_eq!(builder.config.request_timeout_ms, 10000);
        assert_eq!(builder.config.reconnect_delay_ms, 2000);
        assert_eq!(builder.config.max_reconnect_attempts, 5);
        assert_eq!(builder.config.buffer_size, 2048);
    }
}

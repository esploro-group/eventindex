//! External Data Feed Integration
//!
//! Clients for NOAA, ISO, and other external data sources.

#![allow(dead_code)]

use crate::triggers::DataFeedClient;
use anyhow::Result;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::RwLock;

/// NOAA Weather Data Client
pub struct NOAAClient {
    /// API base URL
    base_url: String,
    /// API token
    api_token: Option<String>,
    /// Cache for recent data
    cache: RwLock<HashMap<String, CachedData>>,
    /// Cache TTL in seconds
    cache_ttl_seconds: u64,
}

/// Cached data entry
#[derive(Clone)]
struct CachedData {
    data: Value,
    fetched_at: DateTime<Utc>,
}

impl NOAAClient {
    /// Create a new NOAA client
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.to_string(),
            api_token: None,
            cache: RwLock::new(HashMap::new()),
            cache_ttl_seconds: 300, // 5 minutes
        }
    }

    /// Create with API token
    pub fn with_token(mut self, token: &str) -> Self {
        self.api_token = Some(token.to_string());
        self
    }

    /// Set cache TTL
    pub fn with_cache_ttl(mut self, seconds: u64) -> Self {
        self.cache_ttl_seconds = seconds;
        self
    }

    /// Check if cached data is still valid
    fn is_cache_valid(&self, cached: &CachedData) -> bool {
        let age = Utc::now().signed_duration_since(cached.fetched_at);
        age.num_seconds() < self.cache_ttl_seconds as i64
    }

    /// Get data from cache if valid
    fn get_cached(&self, location: &str) -> Option<Value> {
        let cache = self.cache.read().unwrap();
        if let Some(cached) = cache.get(location) {
            if self.is_cache_valid(cached) {
                return Some(cached.data.clone());
            }
        }
        None
    }

    /// Store data in cache
    fn set_cached(&self, location: &str, data: Value) {
        let mut cache = self.cache.write().unwrap();
        cache.insert(
            location.to_string(),
            CachedData {
                data,
                fetched_at: Utc::now(),
            },
        );
    }
}

#[async_trait::async_trait]
impl DataFeedClient for NOAAClient {
    async fn fetch_current(&self, location: &str) -> Result<Value> {
        // Check cache first
        if let Some(cached) = self.get_cached(location) {
            return Ok(cached);
        }

        // In production, this would make HTTP requests to NOAA API
        // For now, return simulated data based on location
        let data = simulate_noaa_data(location);

        self.set_cached(location, data.clone());
        Ok(data)
    }

    async fn fetch_historical(
        &self,
        location: &str,
        _from: DateTime<Utc>,
        _to: DateTime<Utc>,
    ) -> Result<Vec<Value>> {
        // In production, query historical weather data
        Ok(vec![simulate_noaa_data(location)])
    }

    fn name(&self) -> &str {
        "NOAA"
    }
}

/// Simulate NOAA data for testing
fn simulate_noaa_data(location: &str) -> Value {
    // Return realistic mock data based on location
    serde_json::json!({
        "location": location,
        "timestamp": Utc::now().to_rfc3339(),
        "temperature_celsius": 25.5,
        "temperature_fahrenheit": 77.9,
        "precipitation_mm": 0.0,
        "wind_speed_mph": 15.0,
        "humidity_percent": 65.0,
        "category": 0,  // Hurricane category (0 = none)
        "consecutive_days": 0,
        "alerts": []
    })
}

/// ISO Grid Data Client (for power/energy markets)
pub struct ISOClient {
    /// ISO region (e.g., "ERCOT", "CAISO", "PJM")
    region: String,
    /// API base URL
    base_url: String,
    /// API credentials
    credentials: Option<ISOCredentials>,
    /// Cache
    cache: RwLock<HashMap<String, CachedData>>,
    /// Cache TTL
    cache_ttl_seconds: u64,
}

/// ISO API credentials
#[derive(Clone)]
pub struct ISOCredentials {
    pub username: String,
    pub password: String,
}

/// ISO outage data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ISOOutageData {
    /// Region identifier
    pub region: String,
    /// Current outage status
    pub outage_active: bool,
    /// Outage duration in hours
    pub duration_hours: u32,
    /// Number of affected customers
    pub affected_customers: u64,
    /// Outage type
    pub outage_type: String,
    /// Current load (MW)
    pub current_load_mw: f64,
    /// Available capacity (MW)
    pub available_capacity_mw: f64,
    /// Emergency level (1-3, 0 = none)
    pub emergency_level: u8,
    /// Timestamp
    pub timestamp: DateTime<Utc>,
}

impl ISOClient {
    /// Create a new ISO client
    pub fn new(region: &str, base_url: &str) -> Self {
        Self {
            region: region.to_string(),
            base_url: base_url.to_string(),
            credentials: None,
            cache: RwLock::new(HashMap::new()),
            cache_ttl_seconds: 60, // 1 minute for grid data
        }
    }

    /// Set credentials
    pub fn with_credentials(mut self, username: &str, password: &str) -> Self {
        self.credentials = Some(ISOCredentials {
            username: username.to_string(),
            password: password.to_string(),
        });
        self
    }

    /// Check cache validity
    fn is_cache_valid(&self, cached: &CachedData) -> bool {
        let age = Utc::now().signed_duration_since(cached.fetched_at);
        age.num_seconds() < self.cache_ttl_seconds as i64
    }

    /// Get cached data
    fn get_cached(&self, key: &str) -> Option<Value> {
        let cache = self.cache.read().unwrap();
        if let Some(cached) = cache.get(key) {
            if self.is_cache_valid(cached) {
                return Some(cached.data.clone());
            }
        }
        None
    }

    /// Set cached data
    fn set_cached(&self, key: &str, data: Value) {
        let mut cache = self.cache.write().unwrap();
        cache.insert(
            key.to_string(),
            CachedData {
                data,
                fetched_at: Utc::now(),
            },
        );
    }
}

#[async_trait::async_trait]
impl DataFeedClient for ISOClient {
    async fn fetch_current(&self, location: &str) -> Result<Value> {
        let cache_key = format!("{}:{}", self.region, location);

        if let Some(cached) = self.get_cached(&cache_key) {
            return Ok(cached);
        }

        // Simulate ISO data
        let data = simulate_iso_data(&self.region, location);

        self.set_cached(&cache_key, data.clone());
        Ok(data)
    }

    async fn fetch_historical(
        &self,
        location: &str,
        _from: DateTime<Utc>,
        _to: DateTime<Utc>,
    ) -> Result<Vec<Value>> {
        Ok(vec![simulate_iso_data(&self.region, location)])
    }

    fn name(&self) -> &str {
        "ISO"
    }
}

/// Simulate ISO data
fn simulate_iso_data(region: &str, _location: &str) -> Value {
    serde_json::json!({
        "region": region,
        "timestamp": Utc::now().to_rfc3339(),
        "outage_active": false,
        "duration_hours": 0,
        "affected_customers": 0,
        "outage_type": "None",
        "current_load_mw": 45000.0,
        "available_capacity_mw": 60000.0,
        "emergency_level": 0,
        "lmp_price": 35.50,  // Locational Marginal Price
        "ancillary_services": {
            "regulation_up": 12.00,
            "regulation_down": 8.50,
            "spinning_reserve": 5.25
        }
    })
}

/// Port Authority Data Client
pub struct PortAuthorityClient {
    /// Port ID
    port_id: String,
    /// API base URL
    base_url: String,
    /// Cache
    cache: RwLock<HashMap<String, CachedData>>,
    /// Cache TTL
    cache_ttl_seconds: u64,
}

/// Port congestion data
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortCongestionData {
    /// Port identifier
    pub port_id: String,
    /// Port name
    pub port_name: String,
    /// Current congestion level
    pub congestion_level: String,
    /// Number of vessels waiting
    pub vessels_waiting: u32,
    /// Average wait time (days)
    pub avg_wait_days: f64,
    /// Duration of current congestion (days)
    pub duration_days: u32,
    /// Container dwell time (days)
    pub container_dwell_days: f64,
    /// Berth utilization percentage
    pub berth_utilization_pct: f64,
    /// Timestamp
    pub timestamp: DateTime<Utc>,
}

impl PortAuthorityClient {
    /// Create a new port authority client
    pub fn new(port_id: &str, base_url: &str) -> Self {
        Self {
            port_id: port_id.to_string(),
            base_url: base_url.to_string(),
            cache: RwLock::new(HashMap::new()),
            cache_ttl_seconds: 3600, // 1 hour for port data
        }
    }

    /// Check cache validity
    fn is_cache_valid(&self, cached: &CachedData) -> bool {
        let age = Utc::now().signed_duration_since(cached.fetched_at);
        age.num_seconds() < self.cache_ttl_seconds as i64
    }

    /// Get cached data
    fn get_cached(&self, key: &str) -> Option<Value> {
        let cache = self.cache.read().unwrap();
        if let Some(cached) = cache.get(key) {
            if self.is_cache_valid(cached) {
                return Some(cached.data.clone());
            }
        }
        None
    }

    /// Set cached data
    fn set_cached(&self, key: &str, data: Value) {
        let mut cache = self.cache.write().unwrap();
        cache.insert(
            key.to_string(),
            CachedData {
                data,
                fetched_at: Utc::now(),
            },
        );
    }
}

#[async_trait::async_trait]
impl DataFeedClient for PortAuthorityClient {
    async fn fetch_current(&self, location: &str) -> Result<Value> {
        if let Some(cached) = self.get_cached(location) {
            return Ok(cached);
        }

        let data = simulate_port_data(location);

        self.set_cached(location, data.clone());
        Ok(data)
    }

    async fn fetch_historical(
        &self,
        location: &str,
        _from: DateTime<Utc>,
        _to: DateTime<Utc>,
    ) -> Result<Vec<Value>> {
        Ok(vec![simulate_port_data(location)])
    }

    fn name(&self) -> &str {
        "PortAuthority"
    }
}

/// Simulate port data
fn simulate_port_data(port_id: &str) -> Value {
    serde_json::json!({
        "port_id": port_id,
        "port_name": format!("Port of {}", port_id),
        "timestamp": Utc::now().to_rfc3339(),
        "congestion_level": "Low",
        "severity": "Low",
        "vessels_waiting": 5,
        "avg_wait_days": 1.5,
        "duration_days": 0,
        "container_dwell_days": 3.2,
        "berth_utilization_pct": 72.5,
        "teu_throughput_daily": 15000,
        "truck_turn_time_minutes": 45
    })
}

/// EventIndex Surface Data Client
pub struct EventIndexClient {
    /// API base URL
    base_url: String,
    /// API key
    api_key: Option<String>,
    /// Cache
    cache: RwLock<HashMap<String, CachedData>>,
    /// Cache TTL
    cache_ttl_seconds: u64,
}

impl EventIndexClient {
    /// Create a new EventIndex client
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.to_string(),
            api_key: None,
            cache: RwLock::new(HashMap::new()),
            cache_ttl_seconds: 10, // Very short for real-time pricing
        }
    }

    /// Set API key
    pub fn with_api_key(mut self, key: &str) -> Self {
        self.api_key = Some(key.to_string());
        self
    }

    /// Check cache validity
    fn is_cache_valid(&self, cached: &CachedData) -> bool {
        let age = Utc::now().signed_duration_since(cached.fetched_at);
        age.num_seconds() < self.cache_ttl_seconds as i64
    }

    /// Get cached data
    fn get_cached(&self, key: &str) -> Option<Value> {
        let cache = self.cache.read().unwrap();
        if let Some(cached) = cache.get(key) {
            if self.is_cache_valid(cached) {
                return Some(cached.data.clone());
            }
        }
        None
    }

    /// Set cached data
    fn set_cached(&self, key: &str, data: Value) {
        let mut cache = self.cache.write().unwrap();
        cache.insert(
            key.to_string(),
            CachedData {
                data,
                fetched_at: Utc::now(),
            },
        );
    }
}

#[async_trait::async_trait]
impl DataFeedClient for EventIndexClient {
    async fn fetch_current(&self, surface_id: &str) -> Result<Value> {
        if let Some(cached) = self.get_cached(surface_id) {
            return Ok(cached);
        }

        // In production, this would call the EventIndex API
        let data = serde_json::json!({
            "surface_id": surface_id,
            "timestamp": Utc::now().to_rfc3339(),
            "mid_price": 0.65,
            "bid": 0.63,
            "ask": 0.67,
            "volume_24h": 15000,
            "implied_probability": 0.65
        });

        self.set_cached(surface_id, data.clone());
        Ok(data)
    }

    async fn fetch_historical(
        &self,
        surface_id: &str,
        _from: DateTime<Utc>,
        _to: DateTime<Utc>,
    ) -> Result<Vec<Value>> {
        Ok(vec![self.fetch_current(surface_id).await?])
    }

    fn name(&self) -> &str {
        "EventIndex"
    }
}

/// Generic HTTP API Client for custom data sources
pub struct CustomAPIClient {
    /// API URL
    url: String,
    /// Authorization header
    auth_header: Option<String>,
    /// Cache
    cache: RwLock<HashMap<String, CachedData>>,
    /// Cache TTL
    cache_ttl_seconds: u64,
}

impl CustomAPIClient {
    /// Create a new custom API client
    pub fn new(url: &str) -> Self {
        Self {
            url: url.to_string(),
            auth_header: None,
            cache: RwLock::new(HashMap::new()),
            cache_ttl_seconds: 60,
        }
    }

    /// Set authorization header
    pub fn with_auth(mut self, auth: &str) -> Self {
        self.auth_header = Some(auth.to_string());
        self
    }

    /// Set cache TTL
    pub fn with_cache_ttl(mut self, seconds: u64) -> Self {
        self.cache_ttl_seconds = seconds;
        self
    }

    /// Check cache validity
    fn is_cache_valid(&self, cached: &CachedData) -> bool {
        let age = Utc::now().signed_duration_since(cached.fetched_at);
        age.num_seconds() < self.cache_ttl_seconds as i64
    }

    /// Get cached data
    fn get_cached(&self, key: &str) -> Option<Value> {
        let cache = self.cache.read().unwrap();
        if let Some(cached) = cache.get(key) {
            if self.is_cache_valid(cached) {
                return Some(cached.data.clone());
            }
        }
        None
    }

    /// Set cached data
    fn set_cached(&self, key: &str, data: Value) {
        let mut cache = self.cache.write().unwrap();
        cache.insert(
            key.to_string(),
            CachedData {
                data,
                fetched_at: Utc::now(),
            },
        );
    }
}

#[async_trait::async_trait]
impl DataFeedClient for CustomAPIClient {
    async fn fetch_current(&self, endpoint: &str) -> Result<Value> {
        let cache_key = format!("{}:{}", self.url, endpoint);

        if let Some(cached) = self.get_cached(&cache_key) {
            return Ok(cached);
        }

        // In production, this would make HTTP requests
        // For now, return empty object
        let data = serde_json::json!({
            "endpoint": endpoint,
            "timestamp": Utc::now().to_rfc3339(),
            "status": "ok"
        });

        self.set_cached(&cache_key, data.clone());
        Ok(data)
    }

    async fn fetch_historical(
        &self,
        endpoint: &str,
        _from: DateTime<Utc>,
        _to: DateTime<Utc>,
    ) -> Result<Vec<Value>> {
        Ok(vec![self.fetch_current(endpoint).await?])
    }

    fn name(&self) -> &str {
        "CustomAPI"
    }
}

/// Data feed factory for creating clients
pub struct DataFeedFactory;

impl DataFeedFactory {
    /// Create a NOAA client
    pub fn create_noaa(api_token: Option<&str>) -> NOAAClient {
        let client = NOAAClient::new("https://api.weather.gov");
        if let Some(token) = api_token {
            client.with_token(token)
        } else {
            client
        }
    }

    /// Create an ISO client
    pub fn create_iso(region: &str, credentials: Option<(&str, &str)>) -> ISOClient {
        let base_url = match region {
            "ERCOT" => "https://api.ercot.com",
            "CAISO" => "https://api.caiso.com",
            "PJM" => "https://api.pjm.com",
            "MISO" => "https://api.misoenergy.org",
            "NYISO" => "https://api.nyiso.com",
            _ => "https://api.iso.example.com",
        };

        let client = ISOClient::new(region, base_url);
        if let Some((user, pass)) = credentials {
            client.with_credentials(user, pass)
        } else {
            client
        }
    }

    /// Create a port authority client
    pub fn create_port(port_id: &str) -> PortAuthorityClient {
        let base_url = match port_id {
            "USLAX" => "https://api.portoflosangeles.org",
            "USLGB" => "https://api.polb.com",
            "USNYC" => "https://api.panynj.gov",
            "CNSHA" => "https://api.portshanghai.com.cn",
            _ => "https://api.port.example.com",
        };

        PortAuthorityClient::new(port_id, base_url)
    }

    /// Create an EventIndex client
    pub fn create_eventindex(api_key: Option<&str>) -> EventIndexClient {
        let client = EventIndexClient::new("https://api.eventindex.io");
        if let Some(key) = api_key {
            client.with_api_key(key)
        } else {
            client
        }
    }

    /// Create a custom API client
    pub fn create_custom(url: &str, auth: Option<&str>) -> CustomAPIClient {
        let client = CustomAPIClient::new(url);
        if let Some(auth) = auth {
            client.with_auth(auth)
        } else {
            client
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_noaa_client_caching() {
        let client = NOAAClient::new("https://api.weather.gov").with_cache_ttl(300);

        // First fetch
        let data1 = client.fetch_current("Florida").await.unwrap();
        assert!(data1.get("location").is_some());

        // Second fetch should come from cache
        let data2 = client.fetch_current("Florida").await.unwrap();
        assert_eq!(data1.get("location"), data2.get("location"));
    }

    #[tokio::test]
    async fn test_iso_client() {
        let client = ISOClient::new("ERCOT", "https://api.ercot.com");

        let data = client.fetch_current("HOUSTON").await.unwrap();
        assert_eq!(data.get("region").unwrap().as_str().unwrap(), "ERCOT");
        assert!(data.get("current_load_mw").is_some());
    }

    #[tokio::test]
    async fn test_port_client() {
        let client = PortAuthorityClient::new("USLAX", "https://api.portoflosangeles.org");

        let data = client.fetch_current("USLAX").await.unwrap();
        assert!(data.get("port_id").is_some());
        assert!(data.get("congestion_level").is_some());
    }

    #[tokio::test]
    async fn test_eventindex_client() {
        let client = EventIndexClient::new("https://api.eventindex.io");

        let data = client.fetch_current("FDA-DRUG-001").await.unwrap();
        assert!(data.get("surface_id").is_some());
        assert!(data.get("mid_price").is_some());
    }

    #[tokio::test]
    async fn test_data_feed_factory() {
        let noaa = DataFeedFactory::create_noaa(None);
        assert_eq!(noaa.name(), "NOAA");

        let iso = DataFeedFactory::create_iso("ERCOT", None);
        assert_eq!(iso.name(), "ISO");

        let port = DataFeedFactory::create_port("USLAX");
        assert_eq!(port.name(), "PortAuthority");

        let eventindex = DataFeedFactory::create_eventindex(None);
        assert_eq!(eventindex.name(), "EventIndex");
    }

    #[test]
    fn test_simulated_data_structure() {
        let noaa_data = simulate_noaa_data("Texas");
        assert!(noaa_data.get("temperature_celsius").is_some());
        assert!(noaa_data.get("precipitation_mm").is_some());
        assert!(noaa_data.get("category").is_some());

        let iso_data = simulate_iso_data("ERCOT", "HOUSTON");
        assert!(iso_data.get("current_load_mw").is_some());
        assert!(iso_data.get("available_capacity_mw").is_some());
        assert!(iso_data.get("lmp_price").is_some());

        let port_data = simulate_port_data("USLAX");
        assert!(port_data.get("vessels_waiting").is_some());
        assert!(port_data.get("congestion_level").is_some());
    }
}

# Deployment

This guide covers production deployment strategies for EventIndex.

## Deployment Options

| Option | Best For | Complexity |
|--------|----------|------------|
| Docker Compose | Small deployments, development | Low |
| Kubernetes | Production, scaling | Medium |
| Bare Metal | Maximum performance | High |

## Docker Compose

### Basic Setup

```yaml
# docker-compose.yml
version: '3.8'

services:
  eventindex:
    image: ghcr.io/skelf-research/eventindex:latest
    container_name: eventindex
    ports:
      - "8080:8080"   # API
      - "9090:9090"   # Metrics
    volumes:
      - eventindex-data:/app/data
      - ./config:/app/config:ro
    environment:
      - RUST_LOG=info
      - EVENTINDEX_NODE_ID=00000000-0000-0000-0000-000000000001
      - API_PORT=8080
      - METRICS_PORT=9090
    restart: unless-stopped
    healthcheck:
      test: ["CMD", "curl", "-f", "http://localhost:8080/health"]
      interval: 30s
      timeout: 10s
      retries: 3

volumes:
  eventindex-data:
```

### With PostgreSQL

```yaml
version: '3.8'

services:
  eventindex:
    image: ghcr.io/skelf-research/eventindex:latest
    depends_on:
      postgres:
        condition: service_healthy
    environment:
      - DATABASE_URL=postgres://eventindex:password@postgres:5432/eventindex
    # ... rest of config

  postgres:
    image: postgres:15-alpine
    environment:
      - POSTGRES_USER=eventindex
      - POSTGRES_PASSWORD=password
      - POSTGRES_DB=eventindex
    volumes:
      - postgres-data:/var/lib/postgresql/data
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U eventindex"]
      interval: 5s
      timeout: 5s
      retries: 5

volumes:
  eventindex-data:
  postgres-data:
```

### Production Compose

```yaml
version: '3.8'

services:
  eventindex:
    image: ghcr.io/skelf-research/eventindex:v1.0.0
    deploy:
      resources:
        limits:
          cpus: '4'
          memory: 8G
        reservations:
          cpus: '2'
          memory: 4G
    environment:
      - RUST_LOG=info
      - LOG_FORMAT=json
    logging:
      driver: json-file
      options:
        max-size: "100m"
        max-file: "5"
    # ... rest of config
```

### Commands

```bash
# Start
docker compose up -d

# View logs
docker compose logs -f eventindex

# Scale (if using swarm)
docker compose up -d --scale eventindex=3

# Update
docker compose pull
docker compose up -d

# Stop
docker compose down

# Stop and remove volumes
docker compose down -v
```

## Kubernetes

### Namespace

```yaml
# namespace.yaml
apiVersion: v1
kind: Namespace
metadata:
  name: eventindex
```

### ConfigMap

```yaml
# configmap.yaml
apiVersion: v1
kind: ConfigMap
metadata:
  name: eventindex-config
  namespace: eventindex
data:
  RUST_LOG: "info"
  LOG_FORMAT: "json"
  API_PORT: "8080"
  METRICS_PORT: "9090"
```

### Secret

```yaml
# secret.yaml
apiVersion: v1
kind: Secret
metadata:
  name: eventindex-secrets
  namespace: eventindex
type: Opaque
stringData:
  EVENTINDEX_NODE_ID: "00000000-0000-0000-0000-000000000001"
  DATABASE_URL: "postgres://user:password@postgres:5432/eventindex"
```

### Deployment

```yaml
# deployment.yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: eventindex
  namespace: eventindex
spec:
  replicas: 3
  selector:
    matchLabels:
      app: eventindex
  template:
    metadata:
      labels:
        app: eventindex
    spec:
      containers:
        - name: eventindex
          image: ghcr.io/skelf-research/eventindex:v1.0.0
          ports:
            - containerPort: 8080
              name: http
            - containerPort: 9090
              name: metrics
          envFrom:
            - configMapRef:
                name: eventindex-config
            - secretRef:
                name: eventindex-secrets
          resources:
            requests:
              cpu: "1"
              memory: "2Gi"
            limits:
              cpu: "4"
              memory: "8Gi"
          livenessProbe:
            httpGet:
              path: /health
              port: 8080
            initialDelaySeconds: 30
            periodSeconds: 10
          readinessProbe:
            httpGet:
              path: /health
              port: 8080
            initialDelaySeconds: 5
            periodSeconds: 5
          volumeMounts:
            - name: data
              mountPath: /app/data
      volumes:
        - name: data
          persistentVolumeClaim:
            claimName: eventindex-data
```

### Service

```yaml
# service.yaml
apiVersion: v1
kind: Service
metadata:
  name: eventindex
  namespace: eventindex
spec:
  selector:
    app: eventindex
  ports:
    - name: http
      port: 80
      targetPort: 8080
    - name: metrics
      port: 9090
      targetPort: 9090
  type: ClusterIP
```

### Ingress

```yaml
# ingress.yaml
apiVersion: networking.k8s.io/v1
kind: Ingress
metadata:
  name: eventindex
  namespace: eventindex
  annotations:
    kubernetes.io/ingress.class: nginx
    cert-manager.io/cluster-issuer: letsencrypt-prod
spec:
  tls:
    - hosts:
        - api.eventindex.io
      secretName: eventindex-tls
  rules:
    - host: api.eventindex.io
      http:
        paths:
          - path: /
            pathType: Prefix
            backend:
              service:
                name: eventindex
                port:
                  number: 80
```

### PersistentVolumeClaim

```yaml
# pvc.yaml
apiVersion: v1
kind: PersistentVolumeClaim
metadata:
  name: eventindex-data
  namespace: eventindex
spec:
  accessModes:
    - ReadWriteOnce
  resources:
    requests:
      storage: 100Gi
  storageClassName: fast-ssd
```

### HorizontalPodAutoscaler

```yaml
# hpa.yaml
apiVersion: autoscaling/v2
kind: HorizontalPodAutoscaler
metadata:
  name: eventindex
  namespace: eventindex
spec:
  scaleTargetRef:
    apiVersion: apps/v1
    kind: Deployment
    name: eventindex
  minReplicas: 3
  maxReplicas: 10
  metrics:
    - type: Resource
      resource:
        name: cpu
        target:
          type: Utilization
          averageUtilization: 70
```

### Deploy

```bash
# Apply all manifests
kubectl apply -f namespace.yaml
kubectl apply -f configmap.yaml
kubectl apply -f secret.yaml
kubectl apply -f pvc.yaml
kubectl apply -f deployment.yaml
kubectl apply -f service.yaml
kubectl apply -f ingress.yaml
kubectl apply -f hpa.yaml

# Check status
kubectl get pods -n eventindex
kubectl get svc -n eventindex

# View logs
kubectl logs -f -n eventindex deployment/eventindex

# Scale manually
kubectl scale deployment eventindex -n eventindex --replicas=5
```

## High Availability

### Multi-Zone Deployment

```yaml
spec:
  template:
    spec:
      topologySpreadConstraints:
        - maxSkew: 1
          topologyKey: topology.kubernetes.io/zone
          whenUnsatisfiable: DoNotSchedule
          labelSelector:
            matchLabels:
              app: eventindex
```

### Pod Disruption Budget

```yaml
apiVersion: policy/v1
kind: PodDisruptionBudget
metadata:
  name: eventindex-pdb
  namespace: eventindex
spec:
  minAvailable: 2
  selector:
    matchLabels:
      app: eventindex
```

## Bare Metal

### System Requirements

| Component | Minimum | Recommended |
|-----------|---------|-------------|
| CPU | 4 cores | 16+ cores |
| RAM | 8 GB | 64+ GB |
| Disk | 100 GB SSD | 1+ TB NVMe |
| Network | 1 Gbps | 10 Gbps |

### Installation

```bash
# Download binary
curl -LO https://github.com/Skelf-Research/eventindex/releases/latest/download/eventindex-linux-amd64.tar.gz
tar -xzf eventindex-linux-amd64.tar.gz
sudo mv eventindex /usr/local/bin/

# Create user
sudo useradd -r -s /bin/false eventindex

# Create directories
sudo mkdir -p /var/lib/eventindex/{data,config,keys}
sudo chown -R eventindex:eventindex /var/lib/eventindex

# Copy config
sudo cp config.toml /var/lib/eventindex/config/
```

### Systemd Service

```ini
# /etc/systemd/system/eventindex.service
[Unit]
Description=EventIndex Trading Platform
After=network.target

[Service]
Type=simple
User=eventindex
Group=eventindex
ExecStart=/usr/local/bin/eventindex --config /var/lib/eventindex/config/config.toml
Restart=always
RestartSec=5
LimitNOFILE=65535

Environment=RUST_LOG=info
Environment=SLED_PATH=/var/lib/eventindex/data/sled
Environment=PARQUET_EXPORT_PATH=/var/lib/eventindex/data/parquet

[Install]
WantedBy=multi-user.target
```

```bash
# Enable and start
sudo systemctl daemon-reload
sudo systemctl enable eventindex
sudo systemctl start eventindex

# Check status
sudo systemctl status eventindex
sudo journalctl -u eventindex -f
```

## Backup & Recovery

### Backup Strategy

| Data | Frequency | Retention |
|------|-----------|-----------|
| Sled DB | Hourly | 7 days |
| Configuration | On change | Forever |
| Keys | On change | Forever |
| Parquet | Daily | 1 year |

### Backup Script

```bash
#!/bin/bash
# backup.sh

BACKUP_DIR="/backups/eventindex/$(date +%Y%m%d)"
mkdir -p "$BACKUP_DIR"

# Stop writes (optional)
curl -X POST http://localhost:8080/admin/maintenance

# Backup Sled
cp -r /var/lib/eventindex/data/sled "$BACKUP_DIR/"

# Backup config
cp -r /var/lib/eventindex/config "$BACKUP_DIR/"

# Backup keys
cp -r /var/lib/eventindex/keys "$BACKUP_DIR/"

# Resume
curl -X DELETE http://localhost:8080/admin/maintenance

# Compress
tar -czf "$BACKUP_DIR.tar.gz" "$BACKUP_DIR"
rm -rf "$BACKUP_DIR"

# Upload to S3
aws s3 cp "$BACKUP_DIR.tar.gz" s3://backups/eventindex/
```

### Restore

```bash
# Stop service
sudo systemctl stop eventindex

# Restore from backup
tar -xzf backup.tar.gz -C /var/lib/eventindex/

# Start service
sudo systemctl start eventindex
```

## Security

### TLS Configuration

```bash
# Generate certificates
openssl req -x509 -nodes -days 365 -newkey rsa:2048 \
  -keyout /etc/eventindex/tls.key \
  -out /etc/eventindex/tls.crt

# Configure
API_TLS_CERT=/etc/eventindex/tls.crt
API_TLS_KEY=/etc/eventindex/tls.key
```

### Firewall Rules

```bash
# Allow API
sudo ufw allow 8080/tcp

# Allow metrics (internal only)
sudo ufw allow from 10.0.0.0/8 to any port 9090

# Deny all else
sudo ufw default deny incoming
sudo ufw enable
```

## Upgrade Procedure

### Rolling Update (Kubernetes)

```bash
# Update image
kubectl set image deployment/eventindex \
  eventindex=ghcr.io/skelf-research/eventindex:v1.1.0 \
  -n eventindex

# Monitor rollout
kubectl rollout status deployment/eventindex -n eventindex

# Rollback if needed
kubectl rollout undo deployment/eventindex -n eventindex
```

### Blue-Green (Docker Compose)

```bash
# Start new version
docker compose -f docker-compose-blue.yml up -d

# Test new version
curl http://localhost:8081/health

# Switch traffic (via load balancer)
# ...

# Stop old version
docker compose -f docker-compose-green.yml down
```

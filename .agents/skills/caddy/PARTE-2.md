# 99 — Exemplo Completo: Caddy em Produção com Docker — Parte 2

[Índice](99_EXAMPLE.md)

---

## 3. Docker Compose

```yaml
# docker-compose.yml
version: "3.8"

services:
  # ── Caddy ──────────────────────────────────────────────────
  caddy:
    build:
      context: ./caddy
      dockerfile: Dockerfile
    ports:
      - "80:80"
      - "443:443"
      - "443:443/udp"          # HTTP/3 (QUIC)
      - "2019:2019"            # Admin API (não expor publicamente)
    volumes:
      - caddy_data:/data
      - caddy_config:/config
      - ./caddy/Caddyfile:/etc/caddy/Caddyfile:ro
      - ./caddy/error-pages:/etc/caddy/error-pages:ro
      - ./frontend/dist:/var/www:ro
    restart: unless-stopped
    cap_add:
      - NET_ADMIN              # Necessário para HTTP/3
    networks:
      - frontend
      - backend
    environment:
      - CADDY_ADMIN=:2019
    labels:
      prometheus_job: "caddy"
    logging:
      driver: "json-file"
      options:
        max-size: "10m"
        max-file: "3"

  # ── API ────────────────────────────────────────────────────
  api:
    build: ./api
    expose:
      - "8080"
      - "8081"
      - "8082"
    volumes:
      - api_data:/data
    networks:
      - backend
    environment:
      - DATABASE_URL=postgres://user:pass@db:5432/app
    healthcheck:
      test: ["CMD", "curl", "-f", "http://localhost:8080/health"]
      interval: 30s
      timeout: 3s
      retries: 3
    deploy:
      replicas: 3               # Escalar para 3 instâncias
    restart: unless-stopped
    logging:
      driver: "json-file"
      options:
        max-size: "10m"
        max-file: "3"

  # ── PHP-FPM ────────────────────────────────────────────────
  php-fpm:
    image: php:8.2-fpm
    volumes:
      - ./php-app:/var/www/html
    networks:
      - backend
    healthcheck:
      test: ["CMD", "php-fpm-healthcheck"]
      interval: 30s
      timeout: 3s
      retries: 3
    restart: unless-stopped

  # ── WebSocket ──────────────────────────────────────────────
  websocket:
    build: ./websocket
    expose:
      - "6001"
    networks:
      - backend
    restart: unless-stopped

  # ── Database ───────────────────────────────────────────────
  db:
    image: postgres:16
    volumes:
      - postgres_data:/var/lib/postgresql/data
    networks:
      - backend
    environment:
      POSTGRES_DB: app
      POSTGRES_USER: user
      POSTGRES_PASSWORD: ${DB_PASSWORD}
    restart: unless-stopped

  # ── Redis (cache/session) ────────────────────────────────
  redis:
    image: redis:7-alpine
    volumes:
      - redis_data:/data
    networks:
      - backend
    restart: unless-stopped

  # ── Prometheus ─────────────────────────────────────────────
  prometheus:
    image: prom/prometheus:latest
    volumes:
      - ./prometheus/prometheus.yml:/etc/prometheus/prometheus.yml:ro
      - prometheus_data:/prometheus
    ports:
      - "9090:9090"
    networks:
      - frontend
    restart: unless-stopped
    command:
      - '--config.file=/etc/prometheus/prometheus.yml'
      - '--storage.tsdb.path=/prometheus'
      - '--storage.tsdb.retention.time=30d'

  # ── Grafana ────────────────────────────────────────────────
  grafana:
    image: grafana/grafana:latest
    ports:
      - "3000:3000"
    volumes:
      - grafana_data:/var/lib/grafana
      - ./grafana/provisioning:/etc/grafana/provisioning
    environment:
      - GF_SECURITY_ADMIN_PASSWORD=${GRAFANA_PASSWORD:-admin}
      - GF_INSTALL_PLUGINS=grafana-piechart-panel
    networks:
      - frontend
    restart: unless-stopped

  # ── Loki (logs agregados) ─────────────────────────────────
  loki:
    image: grafana/loki:latest
    ports:
      - "3100:3100"
    volumes:
      - ./loki-config.yaml:/etc/loki/local-config.yaml
      - loki_data:/loki
    networks:
      - frontend
    command: -config.file=/etc/loki/local-config.yaml

volumes:
  caddy_data:
  caddy_config:
  api_data:
  postgres_data:
  redis_data:
  prometheus_data:
  grafana_data:
  loki_data:

networks:
  frontend:
    driver: bridge
  backend:
    driver: bridge
    internal: true              # Backend isolado da internet
```

## 4. Prometheus Config

```yaml
# prometheus/prometheus.yml
global:
  scrape_interval: 15s
  evaluation_interval: 15s

scrape_configs:
  - job_name: 'caddy'
    scrape_interval: 10s
    static_configs:
      - targets: ['caddy:2019']
        labels:
          service: 'caddy'

  - job_name: 'api'
    scrape_interval: 15s
    static_configs:
      - targets: ['api:8080']
        labels:
          service: 'api'

  - job_name: 'node'
    scrape_interval: 30s
    static_configs:
      - targets: ['node-exporter:9100']
```

## 5. Variáveis de Ambiente

```bash
# .env
DOMAIN=example.com
ADMIN_EMAIL=admin@example.com
CLOUDFLARE_API_TOKEN=your_token_here
DB_PASSWORD=strong_password_here
GRAFANA_PASSWORD=admin
```

## 6. Deploy

```bash
# 1. Build e start
docker compose up -d --build

# 2. Verificar logs
docker compose logs -f caddy

# 3. Verificar health
curl -k https://app.example.com/health
curl -k https://api.example.com/health

# 4. Verificar métricas
curl -s http://localhost:2019/metrics | head -20

# 5. Recarregar config sem downtime
docker compose exec caddy caddy reload --config /etc/caddy/Caddyfile

# 6. Backup de certificados
docker compose exec caddy tar czf /tmp/certs.tar.gz -C /data certificates/
docker compose cp caddy:/tmp/certs.tar.gz ./backup/
```

## 7. Checklist de Produção

- [ ] `email` configurado no Caddyfile
- [ ] Portas 80/443 acessíveis externamente
- [ ] DNS apontando para o servidor (A/AAAA records)
- [ ] HTTP/3: UDP 443 aberto no firewall
- [ ] `trusted_proxies` configurado (se atrás de CDN)
- [ ] `max_header_size` e timeouts configurados
- [ ] Rate limiting ativo para endpoints públicos
- [ ] Health checks configurados em todos os serviços
- [ ] Logs com rotação configurada
- [ ] Backup automatizado de certificados
- [ ] Monitoramento (Prometheus + Grafana)
- [ ] `CADDY_ADMIN` não exposto publicamente
- [ ] Usuário não-root (padrão Docker)
- [ ] Secrets gerenciados via Docker secrets ou vault
- [ ] Updates de certificados testados
- [ ] Staging CA testado antes de produção
```


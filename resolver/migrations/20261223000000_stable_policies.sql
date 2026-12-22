-- Keep existing policy keys. Never reuse deleted IDs.
ALTER TABLE domain_rules RENAME TO old_domains;
CREATE TABLE domain_rules (
 id INTEGER PRIMARY KEY AUTOINCREMENT CHECK(id BETWEEN 1 AND 16777215),
 domain TEXT NOT NULL UNIQUE COLLATE NOCASE,
 include_subdomains BOOLEAN NOT NULL DEFAULT 0, interface TEXT
);
INSERT OR IGNORE INTO domain_rules SELECT rowid,lower(trim(domain)),include_subdomains,interface FROM old_domains ORDER BY rowid DESC;
-- Keep case-colliding legacy rows available for manual recovery.
DELETE FROM old_domains WHERE rowid IN (SELECT id FROM domain_rules);
ALTER TABLE old_domains RENAME TO legacy_domain_conflicts;
ALTER TABLE ip_rules RENAME TO old_ips;
CREATE TABLE ip_rules (
 id INTEGER PRIMARY KEY AUTOINCREMENT CHECK(id BETWEEN 1 AND 16777215),
 subnet TEXT NOT NULL UNIQUE, interface TEXT
);
INSERT INTO ip_rules SELECT rowid,subnet,interface FROM old_ips;
DROP TABLE old_ips;
DELETE FROM list_domains WHERE list_id IN (SELECT id FROM domain_lists WHERE url LIKE 'geosite://%');
DELETE FROM list_ips WHERE list_id IN (SELECT id FROM ip_lists WHERE url LIKE 'geoip://%');
UPDATE list_domains SET domain=lower(trim(domain));
UPDATE geosite_data SET domain=lower(domain) WHERE type IN (0,2,3);
CREATE INDEX idx_list_domains_list ON list_domains(list_id);
CREATE INDEX idx_list_ips_list ON list_ips(list_id);
CREATE INDEX idx_geo_plain ON geosite_data(category, domain) WHERE type=0;
CREATE TABLE leases(fake TEXT PRIMARY KEY, real TEXT NOT NULL, policy INTEGER NOT NULL, mark INTEGER NOT NULL, expires INTEGER NOT NULL);
CREATE INDEX leases_expiry ON leases(expires);
CREATE TABLE changes(id INTEGER PRIMARY KEY, generation INTEGER NOT NULL);
INSERT INTO changes VALUES (1,0);
CREATE TRIGGER revision_ip_rules_INSERT AFTER INSERT ON ip_rules BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_ip_rules_UPDATE AFTER UPDATE ON ip_rules BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_ip_rules_DELETE AFTER DELETE ON ip_rules BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_ip_lists_INSERT AFTER INSERT ON ip_lists BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_ip_lists_UPDATE AFTER UPDATE ON ip_lists BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_ip_lists_DELETE AFTER DELETE ON ip_lists BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_domain_rules_INSERT AFTER INSERT ON domain_rules BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_domain_rules_UPDATE AFTER UPDATE ON domain_rules BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_domain_rules_DELETE AFTER DELETE ON domain_rules BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_domain_lists_INSERT AFTER INSERT ON domain_lists BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_domain_lists_UPDATE AFTER UPDATE ON domain_lists BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_domain_lists_DELETE AFTER DELETE ON domain_lists BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_geo_sources_INSERT AFTER INSERT ON geo_sources BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_geo_sources_UPDATE AFTER UPDATE ON geo_sources BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER revision_geo_sources_DELETE AFTER DELETE ON geo_sources BEGIN UPDATE changes SET generation=generation+1; END;
CREATE TRIGGER limit_domain_lists AFTER INSERT ON domain_lists WHEN NEW.id > 16777215 BEGIN SELECT RAISE(ABORT,'policy id exhausted'); END;
CREATE TRIGGER limit_ip_lists AFTER INSERT ON ip_lists WHEN NEW.id > 16777215 BEGIN SELECT RAISE(ABORT,'policy id exhausted'); END;

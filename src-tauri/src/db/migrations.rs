use rusqlite::Connection;

use crate::error::AppResult;

pub const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS system_config (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS processed_operations (
    client_op_id TEXT PRIMARY KEY,
    result_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS users (
    id TEXT PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    first_name TEXT NOT NULL,
    last_name TEXT NOT NULL,
    email TEXT,
    badge_number TEXT,
    role TEXT NOT NULL,
    auth_source TEXT NOT NULL DEFAULT 'local',
    entra_oid TEXT UNIQUE,
    password_hash TEXT,
    pin_hash TEXT,
    default_site_id TEXT,
    active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sites (
    id TEXT PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    agency_division TEXT,
    address TEXT,
    tag_prefix TEXT NOT NULL DEFAULT 'ARM',
    custom_asset_types_json TEXT NOT NULL DEFAULT '[]',
    custom_fields_schema_json TEXT NOT NULL DEFAULT '[]',
    active INTEGER NOT NULL DEFAULT 1,
    row_version INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS site_locations (
    id TEXT PRIMARY KEY,
    site_id TEXT NOT NULL REFERENCES sites(id),
    parent_id TEXT REFERENCES site_locations(id),
    location_type TEXT NOT NULL,
    name TEXT NOT NULL,
    code TEXT NOT NULL,
    capacity INTEGER
);

CREATE TABLE IF NOT EXISTS catalog_calibers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    category TEXT NOT NULL,
    aliases_json TEXT NOT NULL DEFAULT '[]',
    metric_designation TEXT
);

CREATE TABLE IF NOT EXISTS catalog_manufacturers (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    category TEXT NOT NULL,
    country TEXT
);

CREATE TABLE IF NOT EXISTS bom_blueprints (
    id TEXT PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    platform_category TEXT NOT NULL,
    description TEXT,
    is_builtin INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS bom_blueprint_nodes (
    id TEXT PRIMARY KEY,
    blueprint_id TEXT NOT NULL REFERENCES bom_blueprints(id),
    parent_node_id TEXT REFERENCES bom_blueprint_nodes(id),
    part_code TEXT NOT NULL,
    subsystem TEXT NOT NULL,
    display_name TEXT NOT NULL,
    criticality TEXT NOT NULL,
    is_serialized INTEGER NOT NULL DEFAULT 0,
    service_interval_rounds INTEGER,
    service_interval_days INTEGER,
    armorer_spec_notes TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS assets (
    id TEXT PRIMARY KEY,
    asset_tag TEXT NOT NULL UNIQUE,
    barcode_value TEXT NOT NULL UNIQUE,
    serial_number TEXT NOT NULL UNIQUE,
    category TEXT NOT NULL,
    subcategory TEXT,
    manufacturer_id TEXT REFERENCES catalog_manufacturers(id),
    manufacturer_name TEXT NOT NULL,
    model TEXT NOT NULL,
    caliber_id TEXT REFERENCES catalog_calibers(id),
    caliber_name TEXT,
    action_type TEXT,
    barrel_length_in REAL,
    overall_length_in REAL,
    weight_oz REAL,
    finish TEXT,
    site_id TEXT NOT NULL REFERENCES sites(id),
    location_id TEXT REFERENCES site_locations(id),
    status TEXT NOT NULL DEFAULT 'in_vault',
    condition TEXT NOT NULL DEFAULT 'serviceable',
    round_count INTEGER NOT NULL DEFAULT 0,
    assigned_user_id TEXT REFERENCES users(id),
    assigned_user_name TEXT,
    blueprint_id TEXT REFERENCES bom_blueprints(id),
    nfa_regulated INTEGER NOT NULL DEFAULT 0,
    nfa_tax_stamp TEXT,
    acquisition_date TEXT,
    acquisition_cost REAL,
    last_cleaned_at TEXT,
    last_inspected_at TEXT,
    custom_fields_json TEXT NOT NULL DEFAULT '{}',
    notes TEXT,
    row_version INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS asset_groups (
    id TEXT PRIMARY KEY,
    site_id TEXT REFERENCES sites(id),
    name TEXT NOT NULL,
    description TEXT,
    group_type TEXT NOT NULL,
    filter_rule_json TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS asset_group_members (
    group_id TEXT NOT NULL REFERENCES asset_groups(id),
    asset_id TEXT NOT NULL REFERENCES assets(id),
    added_at TEXT NOT NULL,
    PRIMARY KEY (group_id, asset_id)
);

CREATE TABLE IF NOT EXISTS asset_components (
    id TEXT PRIMARY KEY,
    asset_id TEXT NOT NULL REFERENCES assets(id),
    blueprint_node_id TEXT REFERENCES bom_blueprint_nodes(id),
    parent_component_id TEXT REFERENCES asset_components(id),
    part_code TEXT NOT NULL,
    subsystem TEXT NOT NULL,
    display_name TEXT NOT NULL,
    criticality TEXT NOT NULL,
    is_serialized INTEGER NOT NULL DEFAULT 0,
    manufacturer_name TEXT,
    part_number TEXT,
    component_serial TEXT,
    is_aftermarket INTEGER NOT NULL DEFAULT 0,
    condition TEXT NOT NULL DEFAULT 'serviceable',
    status TEXT NOT NULL DEFAULT 'installed',
    round_count INTEGER NOT NULL DEFAULT 0,
    service_interval_rounds INTEGER,
    service_interval_days INTEGER,
    installed_at TEXT NOT NULL,
    removed_at TEXT,
    disposition TEXT,
    replaces_component_id TEXT REFERENCES asset_components(id),
    armorer_spec_notes TEXT,
    notes TEXT
);

CREATE TABLE IF NOT EXISTS repair_work_orders (
    id TEXT PRIMARY KEY,
    work_order_number TEXT NOT NULL UNIQUE,
    asset_id TEXT NOT NULL REFERENCES assets(id),
    batch_id TEXT,
    work_type TEXT NOT NULL,
    status TEXT NOT NULL,
    priority TEXT NOT NULL DEFAULT 'normal',
    summary TEXT NOT NULL,
    armorer_user_id TEXT NOT NULL REFERENCES users(id),
    armorer_name TEXT NOT NULL,
    gauge_readings_json TEXT,
    function_check_passed INTEGER,
    labor_minutes INTEGER,
    parts_cost REAL,
    detailed_notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    completed_at TEXT
);

CREATE TABLE IF NOT EXISTS component_history (
    id TEXT PRIMARY KEY,
    asset_id TEXT NOT NULL REFERENCES assets(id),
    component_id TEXT NOT NULL REFERENCES asset_components(id),
    part_code TEXT NOT NULL,
    component_name TEXT NOT NULL,
    work_order_id TEXT REFERENCES repair_work_orders(id),
    action TEXT NOT NULL,
    performed_by_user_id TEXT NOT NULL REFERENCES users(id),
    performed_by_name TEXT NOT NULL,
    old_part_summary TEXT,
    new_part_summary TEXT,
    gauge_readings_json TEXT,
    notes TEXT,
    occurred_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS custody_transactions (
    id TEXT PRIMARY KEY,
    asset_id TEXT NOT NULL REFERENCES assets(id),
    action TEXT NOT NULL,
    actor_user_id TEXT NOT NULL REFERENCES users(id),
    actor_name TEXT NOT NULL,
    recipient_user_id TEXT REFERENCES users(id),
    recipient_name TEXT NOT NULL,
    recipient_badge TEXT,
    purpose TEXT,
    expected_return_at TEXT,
    condition TEXT NOT NULL,
    rounds_fired INTEGER NOT NULL DEFAULT 0,
    malfunctions_reported TEXT,
    notes TEXT,
    occurred_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS site_transfers (
    id TEXT PRIMARY KEY,
    transfer_number TEXT NOT NULL UNIQUE,
    transfer_type TEXT NOT NULL,
    origin_site_id TEXT NOT NULL REFERENCES sites(id),
    dest_site_id TEXT NOT NULL REFERENCES sites(id),
    status TEXT NOT NULL,
    expires_at TEXT,
    reminder_days_json TEXT NOT NULL DEFAULT '[7,3,1]',
    initiator_user_id TEXT NOT NULL REFERENCES users(id),
    initiator_name TEXT NOT NULL,
    initiator_signed_at TEXT NOT NULL,
    origin_approver_user_id TEXT REFERENCES users(id),
    origin_approver_name TEXT,
    origin_approved_at TEXT,
    receiver_user_id TEXT REFERENCES users(id),
    receiver_name TEXT,
    received_at TEXT,
    returned_at TEXT,
    notes TEXT,
    row_version INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS site_transfer_items (
    id TEXT PRIMARY KEY,
    transfer_id TEXT NOT NULL REFERENCES site_transfers(id),
    asset_id TEXT NOT NULL REFERENCES assets(id),
    dispatched_verified INTEGER NOT NULL DEFAULT 0,
    received_verified INTEGER NOT NULL DEFAULT 0,
    returned_verified INTEGER NOT NULL DEFAULT 0,
    discrepancy_notes TEXT
);

CREATE TABLE IF NOT EXISTS maintenance_schedules (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT,
    task_instructions TEXT NOT NULL,
    filter_rule_json TEXT NOT NULL,
    trigger_type TEXT NOT NULL,
    interval_days INTEGER,
    interval_rounds INTEGER,
    assigned_user_id TEXT NOT NULL REFERENCES users(id),
    assigned_user_name TEXT NOT NULL,
    active INTEGER NOT NULL DEFAULT 1,
    last_evaluated_at TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS maintenance_tasks (
    id TEXT PRIMARY KEY,
    schedule_id TEXT NOT NULL REFERENCES maintenance_schedules(id),
    asset_id TEXT NOT NULL REFERENCES assets(id),
    assigned_user_id TEXT NOT NULL REFERENCES users(id),
    assigned_user_name TEXT NOT NULL,
    due_at TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    completed_at TEXT,
    completed_by_user_id TEXT REFERENCES users(id),
    completed_by_name TEXT,
    completion_notes TEXT,
    work_order_id TEXT REFERENCES repair_work_orders(id),
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS notifications (
    id TEXT PRIMARY KEY,
    user_id TEXT REFERENCES users(id),
    severity TEXT NOT NULL,
    category TEXT NOT NULL,
    title TEXT NOT NULL,
    message TEXT NOT NULL,
    entity_type TEXT,
    entity_id TEXT,
    read INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ammo_lots (
    id TEXT PRIMARY KEY,
    site_id TEXT NOT NULL REFERENCES sites(id),
    location_id TEXT REFERENCES site_locations(id),
    caliber_id TEXT REFERENCES catalog_calibers(id),
    caliber_name TEXT NOT NULL,
    manufacturer_name TEXT NOT NULL,
    product_name TEXT NOT NULL,
    grain_weight REAL,
    bullet_type TEXT NOT NULL,
    lot_number TEXT NOT NULL,
    qty_rounds INTEGER NOT NULL DEFAULT 0,
    rounds_per_box INTEGER NOT NULL DEFAULT 50,
    low_stock_threshold INTEGER NOT NULL DEFAULT 500,
    cost_per_round REAL,
    expiration_date TEXT,
    notes TEXT,
    row_version INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS ammo_transactions (
    id TEXT PRIMARY KEY,
    ammo_lot_id TEXT NOT NULL REFERENCES ammo_lots(id),
    action TEXT NOT NULL,
    delta_rounds INTEGER NOT NULL,
    actor_user_id TEXT NOT NULL REFERENCES users(id),
    actor_name TEXT NOT NULL,
    recipient_name TEXT,
    linked_asset_id TEXT REFERENCES assets(id),
    notes TEXT,
    occurred_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS import_mapping_presets (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    mapping_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS report_templates (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    config_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS audit_ledger (
    seq_id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_uuid TEXT NOT NULL UNIQUE,
    occurred_at TEXT NOT NULL,
    actor_user_id TEXT NOT NULL,
    actor_name TEXT NOT NULL,
    actor_auth_mode TEXT NOT NULL,
    signature_hash TEXT,
    site_id TEXT,
    action_type TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    batch_id TEXT,
    summary TEXT NOT NULL,
    before_json TEXT,
    after_json TEXT,
    reason_notes TEXT,
    workstation_id TEXT NOT NULL,
    prev_hash TEXT NOT NULL,
    entry_hash TEXT NOT NULL UNIQUE
);

-- Immutability triggers on audit_ledger
CREATE TRIGGER IF NOT EXISTS trg_audit_ledger_no_update
BEFORE UPDATE ON audit_ledger
BEGIN
    SELECT RAISE(ABORT, 'IMMUTABLE_AUDIT_VIOLATION');
END;

CREATE TRIGGER IF NOT EXISTS trg_audit_ledger_no_delete
BEFORE DELETE ON audit_ledger
BEGIN
    SELECT RAISE(ABORT, 'IMMUTABLE_AUDIT_VIOLATION');
END;

-- Performance & lookup indexes
CREATE INDEX IF NOT EXISTS idx_assets_serial_number ON assets(serial_number);
CREATE INDEX IF NOT EXISTS idx_assets_asset_tag ON assets(asset_tag);
CREATE INDEX IF NOT EXISTS idx_assets_barcode_value ON assets(barcode_value);
CREATE INDEX IF NOT EXISTS idx_assets_site_id ON assets(site_id);
CREATE INDEX IF NOT EXISTS idx_assets_status ON assets(status);
CREATE INDEX IF NOT EXISTS idx_assets_category ON assets(category);
CREATE INDEX IF NOT EXISTS idx_assets_caliber_id ON assets(caliber_id);
CREATE INDEX IF NOT EXISTS idx_assets_manufacturer_id ON assets(manufacturer_id);
CREATE INDEX IF NOT EXISTS idx_assets_assigned_user_id ON assets(assigned_user_id);

CREATE INDEX IF NOT EXISTS idx_asset_components_asset_id ON asset_components(asset_id);
CREATE INDEX IF NOT EXISTS idx_asset_components_status ON asset_components(status);
CREATE INDEX IF NOT EXISTS idx_component_history_asset_id ON component_history(asset_id);
CREATE INDEX IF NOT EXISTS idx_repair_work_orders_asset_id ON repair_work_orders(asset_id);
CREATE INDEX IF NOT EXISTS idx_custody_tx_asset_id ON custody_transactions(asset_id);
CREATE INDEX IF NOT EXISTS idx_custody_tx_occurred_at ON custody_transactions(occurred_at);
CREATE INDEX IF NOT EXISTS idx_site_locations_site_id ON site_locations(site_id);
CREATE INDEX IF NOT EXISTS idx_site_transfers_status ON site_transfers(status);
CREATE INDEX IF NOT EXISTS idx_site_transfers_origin ON site_transfers(origin_site_id);
CREATE INDEX IF NOT EXISTS idx_site_transfers_dest ON site_transfers(dest_site_id);
CREATE INDEX IF NOT EXISTS idx_site_transfer_items_transfer_id ON site_transfer_items(transfer_id);
CREATE INDEX IF NOT EXISTS idx_maintenance_tasks_schedule_asset ON maintenance_tasks(schedule_id, asset_id);
CREATE INDEX IF NOT EXISTS idx_maintenance_tasks_status ON maintenance_tasks(status);
CREATE INDEX IF NOT EXISTS idx_notifications_user_read ON notifications(user_id, read);
CREATE INDEX IF NOT EXISTS idx_ammo_lots_site_id ON ammo_lots(site_id);
CREATE INDEX IF NOT EXISTS idx_ammo_transactions_lot_id ON ammo_transactions(ammo_lot_id);

CREATE INDEX IF NOT EXISTS idx_audit_ledger_entity ON audit_ledger(entity_type, entity_id);
CREATE INDEX IF NOT EXISTS idx_audit_ledger_occurred_at ON audit_ledger(occurred_at);
CREATE INDEX IF NOT EXISTS idx_audit_ledger_action_type ON audit_ledger(action_type);

-- Phase 2: Pre-populated Asset Patterns, Photo Attachments Vault & Multi-Desktop Sync Engine
CREATE TABLE IF NOT EXISTS catalog_asset_patterns (
    id TEXT PRIMARY KEY,
    code TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    category TEXT NOT NULL,
    subcategory TEXT,
    manufacturer_name TEXT NOT NULL,
    model TEXT NOT NULL,
    caliber_name TEXT,
    action_type TEXT,
    barrel_length_in REAL,
    overall_length_in REAL,
    weight_oz REAL,
    finish TEXT,
    blueprint_id TEXT,
    nfa_regulated INTEGER NOT NULL DEFAULT 0,
    notes TEXT,
    tags_json TEXT NOT NULL DEFAULT '[]'
);

CREATE TABLE IF NOT EXISTS asset_photos (
    id TEXT PRIMARY KEY,
    asset_id TEXT NOT NULL REFERENCES assets(id),
    file_name TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    byte_size INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    storage_rel_path TEXT NOT NULL,
    caption TEXT,
    photo_type TEXT NOT NULL DEFAULT 'general',
    captured_by_user_id TEXT NOT NULL,
    captured_by_name TEXT NOT NULL,
    source_device TEXT NOT NULL DEFAULT 'desktop',
    captured_at TEXT NOT NULL,
    active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS sync_changelog (
    seq_id INTEGER PRIMARY KEY AUTOINCREMENT,
    op_id TEXT NOT NULL UNIQUE,
    origin_node_id TEXT NOT NULL,
    hlc_ts TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    natural_key TEXT,
    op_type TEXT NOT NULL,
    actor_user_id TEXT NOT NULL,
    actor_name TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    payload_sha256 TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sync_peers (
    node_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    url TEXT NOT NULL,
    discovery_source TEXT NOT NULL DEFAULT 'manual',
    status TEXT NOT NULL DEFAULT 'offline',
    last_seen_at TEXT,
    last_sync_at TEXT,
    last_pulled_seq INTEGER NOT NULL DEFAULT 0,
    last_pushed_seq INTEGER NOT NULL DEFAULT 0,
    remote_asset_count INTEGER,
    last_error TEXT,
    enabled INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS sync_conflicts (
    id TEXT PRIMARY KEY,
    op_id TEXT NOT NULL,
    peer_node_id TEXT NOT NULL,
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    natural_key TEXT,
    resolution TEXT NOT NULL,
    summary TEXT NOT NULL,
    local_snapshot_json TEXT,
    remote_snapshot_json TEXT,
    resolved INTEGER NOT NULL DEFAULT 0,
    occurred_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_asset_photos_asset_id ON asset_photos(asset_id);
CREATE INDEX IF NOT EXISTS idx_asset_photos_sha ON asset_photos(asset_id, sha256);
CREATE INDEX IF NOT EXISTS idx_sync_changelog_origin_seq ON sync_changelog(origin_node_id, seq_id);
CREATE INDEX IF NOT EXISTS idx_sync_changelog_entity ON sync_changelog(entity_type, entity_id);
CREATE INDEX IF NOT EXISTS idx_sync_changelog_natural_key ON sync_changelog(natural_key);
CREATE INDEX IF NOT EXISTS idx_catalog_asset_patterns_category ON catalog_asset_patterns(category);
"#;

pub fn run_migrations(conn: &Connection) -> AppResult<()> {
    conn.execute_batch(SCHEMA_SQL)?;
    Ok(())
}

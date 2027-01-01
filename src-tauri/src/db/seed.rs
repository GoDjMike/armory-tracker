use chrono::{Duration, Utc};
use rusqlite::{params, Connection};
use uuid::Uuid;

use crate::audit::ledger::{append_audit_entry, AuditWriteParams};
use crate::domain::bom::instantiate_blueprint_for_asset_tx;
use crate::error::AppResult;

struct CaliberSeed {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    aliases: &'static [&'static str],
    metric: Option<&'static str>,
}

struct ManufacturerSeed {
    id: &'static str,
    name: &'static str,
    category: &'static str,
    country: Option<&'static str>,
}

struct BlueprintSeed {
    id: &'static str,
    code: &'static str,
    name: &'static str,
    platform_category: &'static str,
    description: &'static str,
    nodes: &'static [BlueprintNodeSeed],
}

struct BlueprintNodeSeed {
    part_code: &'static str,
    parent_part_code: Option<&'static str>,
    subsystem: &'static str,
    display_name: &'static str,
    criticality: &'static str,
    is_serialized: bool,
    service_interval_rounds: Option<i64>,
    service_interval_days: Option<i64>,
    armorer_spec_notes: &'static str,
}

struct AssetPatternSeed {
    id: &'static str,
    code: &'static str,
    name: &'static str,
    category: &'static str,
    subcategory: &'static str,
    manufacturer_name: &'static str,
    model: &'static str,
    caliber_name: Option<&'static str>,
    action_type: &'static str,
    barrel_length_in: Option<f64>,
    overall_length_in: Option<f64>,
    weight_oz: Option<f64>,
    finish: &'static str,
    blueprint_id: &'static str,
    nfa_regulated: bool,
    notes: &'static str,
    tags: &'static [&'static str],
}

// ============================================================================
// 1. CALIBERS & GAUGES CATALOG (169 ENTRIES WITH IMPORT ALIASES)
// ============================================================================

const CALIBER_SEEDS: &[CaliberSeed] = &[
    // --- Rimfire (12) ---
    CaliberSeed { id: "cal-17-hm2", name: ".17 HM2", category: "rimfire", aliases: &["17 HM2", ".17 Hornady Mach 2", "17 Mach 2"], metric: Some("4.5x18mmR") },
    CaliberSeed { id: "cal-17-hmr", name: ".17 HMR", category: "rimfire", aliases: &["17 HMR", ".17 Hornady Magnum Rimfire", "17HMR"], metric: Some("4.5x27mmR") },
    CaliberSeed { id: "cal-17-wsm", name: ".17 WSM", category: "rimfire", aliases: &["17 WSM", ".17 Winchester Super Magnum"], metric: Some("4.5x30mmR") },
    CaliberSeed { id: "cal-22-short", name: ".22 Short", category: "rimfire", aliases: &["22 Short", ".22S", "22S"], metric: Some("5.6x11mmR") },
    CaliberSeed { id: "cal-22-long", name: ".22 Long", category: "rimfire", aliases: &["22 Long", ".22L"], metric: Some("5.6x15mmR") },
    CaliberSeed { id: "cal-22-lr", name: ".22 LR", category: "rimfire", aliases: &["22LR", "22 LR", ".22 Long Rifle", ".22", "22 cal", "22 Long Rifle"], metric: Some("5.6x15mmR") },
    CaliberSeed { id: "cal-22-wmr", name: ".22 WMR", category: "rimfire", aliases: &["22 WMR", ".22 Mag", "22 Mag", ".22 Magnum", "22 Magnum", ".22 Win Mag"], metric: Some("5.6x27mmR") },
    CaliberSeed { id: "cal-22-cb", name: ".22 CB", category: "rimfire", aliases: &["22 CB", ".22 CB Cap", ".22 Conical Ball"], metric: Some("5.6x7mmR") },
    CaliberSeed { id: "cal-5mm-rrm", name: "5mm Remington Rimfire Magnum", category: "rimfire", aliases: &["5mm RRM", "5mm Rem Mag", "5mm Rimfire"], metric: Some("5x26mmR") },
    CaliberSeed { id: "cal-25-stevens", name: ".25 Stevens", category: "rimfire", aliases: &["25 Stevens", ".25 Stevens Rimfire"], metric: Some("6.4x28mmR") },
    CaliberSeed { id: "cal-32-rf", name: ".32 Rimfire", category: "rimfire", aliases: &["32 Rimfire", ".32 RF", ".32 Short Rimfire", ".32 Long Rimfire"], metric: Some("8x15mmR") },
    CaliberSeed { id: "cal-9mm-flobert", name: "9mm Flobert", category: "rimfire", aliases: &["9mm Garden Gun", "9mm Rimfire"], metric: Some("9x10mmR") },

    // --- Centerfire Handgun (42) ---
    CaliberSeed { id: "cal-25-acp", name: ".25 ACP", category: "handgun", aliases: &["25 ACP", ".25 Auto", "25 Auto", "6.35mm Browning", "6.35x16mmSR"], metric: Some("6.35x16mmSR") },
    CaliberSeed { id: "cal-30-luger", name: ".30 Luger", category: "handgun", aliases: &["30 Luger", "7.65x21mm Parabellum", "7.65mm Luger"], metric: Some("7.65x21mm") },
    CaliberSeed { id: "cal-30-sc", name: ".30 Super Carry", category: "handgun", aliases: &["30 Super Carry", "30 SC", ".30 SC"], metric: Some("7.9x21mm") },
    CaliberSeed { id: "cal-762x25", name: "7.62x25mm Tokarev", category: "handgun", aliases: &["7.62x25", "7.62 Tokarev", "7.62mm Tokarev"], metric: Some("7.62x25mm") },
    CaliberSeed { id: "cal-32-acp", name: ".32 ACP", category: "handgun", aliases: &["32 ACP", ".32 Auto", "32 Auto", "7.65mm Browning", "7.65x17mm"], metric: Some("7.65x17mmSR") },
    CaliberSeed { id: "cal-32-sw", name: ".32 S&W", category: "handgun", aliases: &["32 S&W", ".32 S&W Short"], metric: Some("7.9x15mmR") },
    CaliberSeed { id: "cal-32-swl", name: ".32 S&W Long", category: "handgun", aliases: &["32 S&W Long", ".32 Colt New Police"], metric: Some("7.9x23mmR") },
    CaliberSeed { id: "cal-32-hr", name: ".32 H&R Magnum", category: "handgun", aliases: &["32 H&R Mag", ".32 H&R Mag", "32 H&R Magnum"], metric: Some("7.9x27mmR") },
    CaliberSeed { id: "cal-327-fed", name: ".327 Federal Magnum", category: "handgun", aliases: &["327 Federal", ".327 Fed Mag", "327 Mag"], metric: Some("7.9x30mmR") },
    CaliberSeed { id: "cal-380-acp", name: ".380 ACP", category: "handgun", aliases: &["380 ACP", ".380 Auto", "380 Auto", ".380", "380", "9x17mm", "9mm Kurz", "9mm Short"], metric: Some("9x17mm") },
    CaliberSeed { id: "cal-9x18", name: "9x18mm Makarov", category: "handgun", aliases: &["9x18", "9mm Makarov", "9x18mm", "9mm Mak"], metric: Some("9x18mm") },
    CaliberSeed { id: "cal-9x19", name: "9x19mm Parabellum", category: "handgun", aliases: &["9mm", "9mm Luger", "9x19", "9x19mm", "9mm NATO", "9mm Para", "9mm Parabellum", "9 MM"], metric: Some("9x19mm") },
    CaliberSeed { id: "cal-9x21", name: "9x21mm", category: "handgun", aliases: &["9x21", "9x21mm IMI", "9mm IMI"], metric: Some("9x21mm") },
    CaliberSeed { id: "cal-38-super", name: ".38 Super", category: "handgun", aliases: &["38 Super", ".38 Super Auto", "9x23mmSR"], metric: Some("9x23mmSR") },
    CaliberSeed { id: "cal-38-sw", name: ".38 S&W", category: "handgun", aliases: &["38 S&W", ".38/200", ".38 Colt New Police"], metric: Some("9x20mmR") },
    CaliberSeed { id: "cal-38-spl", name: ".38 Special", category: "handgun", aliases: &["38 Special", ".38 Spl", "38 Spl", ".38 Spc", "38 Spc", "38"], metric: Some("9x29mmR") },
    CaliberSeed { id: "cal-38-spl-p", name: ".38 Special +P", category: "handgun", aliases: &["38 Special +P", ".38 Spl +P", "38 +P"], metric: Some("9x29mmR") },
    CaliberSeed { id: "cal-357-sig", name: ".357 SIG", category: "handgun", aliases: &["357 SIG", ".357 Sig", "9x22mm"], metric: Some("9x22mm") },
    CaliberSeed { id: "cal-357-mag", name: ".357 Magnum", category: "handgun", aliases: &["357 Magnum", ".357 Mag", "357 Mag", ".357", "357"], metric: Some("9x33mmR") },
    CaliberSeed { id: "cal-357-max", name: ".357 Maximum", category: "handgun", aliases: &["357 Maximum", ".357 Rem Max", "357 Max"], metric: Some("9x41mmR") },
    CaliberSeed { id: "cal-57x28", name: "5.7x28mm", category: "handgun", aliases: &["5.7x28", "5.7mm", "5.7 FN", "FN 5.7"], metric: Some("5.7x28mm") },
    CaliberSeed { id: "cal-46x30", name: "4.6x30mm", category: "handgun", aliases: &["4.6x30", "4.6mm HK", "4.6x30mm HK"], metric: Some("4.6x30mm") },
    CaliberSeed { id: "cal-40-sw", name: ".40 S&W", category: "handgun", aliases: &["40 S&W", ".40", "40 cal", ".40 cal", "40SW", "10x22mm"], metric: Some("10x22mm") },
    CaliberSeed { id: "cal-10mm", name: "10mm Auto", category: "handgun", aliases: &["10mm", "10mm Norma", "10x25mm"], metric: Some("10x25mm") },
    CaliberSeed { id: "cal-41-ae", name: ".41 Action Express", category: "handgun", aliases: &["41 AE", ".41 AE"], metric: Some("10.4x22mm") },
    CaliberSeed { id: "cal-41-mag", name: ".41 Remington Magnum", category: "handgun", aliases: &["41 Mag", ".41 Mag", "41 Magnum", ".41 Magnum"], metric: Some("10.4x33mmR") },
    CaliberSeed { id: "cal-44-spl", name: ".44 Special", category: "handgun", aliases: &["44 Special", ".44 Spl", "44 Spl", ".44 S&W Special"], metric: Some("10.9x29mmR") },
    CaliberSeed { id: "cal-44-mag", name: ".44 Remington Magnum", category: "handgun", aliases: &["44 Mag", ".44 Mag", "44 Magnum", ".44 Magnum", ".44"], metric: Some("10.9x33mmR") },
    CaliberSeed { id: "cal-44-40", name: ".44-40 Winchester", category: "handgun", aliases: &["44-40", ".44-40", ".44 WCF", "44 WCF"], metric: Some("10.8x33mmR") },
    CaliberSeed { id: "cal-45-acp", name: ".45 ACP", category: "handgun", aliases: &["45 ACP", ".45 Auto", "45 Auto", ".45", "45 cal", ".45 cal", "11.43x23mm"], metric: Some("11.43x23mm") },
    CaliberSeed { id: "cal-45-gap", name: ".45 GAP", category: "handgun", aliases: &["45 GAP", ".45 Glock Auto Pistol"], metric: Some("11.43x19mm") },
    CaliberSeed { id: "cal-45-super", name: ".45 Super", category: "handgun", aliases: &["45 Super"], metric: Some("11.43x23mm") },
    CaliberSeed { id: "cal-45-colt", name: ".45 Colt", category: "handgun", aliases: &["45 Colt", ".45 Long Colt", "45 Long Colt", ".45 LC", "45 LC"], metric: Some("11.5x33mmR") },
    CaliberSeed { id: "cal-454-casull", name: ".454 Casull", category: "handgun", aliases: &["454 Casull", ".454"], metric: Some("11.5x35mmR") },
    CaliberSeed { id: "cal-455-webley", name: ".455 Webley", category: "handgun", aliases: &["455 Webley", ".455 Mk II"], metric: Some("11.5x19mmR") },
    CaliberSeed { id: "cal-460-sw", name: ".460 S&W Magnum", category: "handgun", aliases: &["460 S&W", ".460 S&W", "460 Mag"], metric: Some("11.5x46mmR") },
    CaliberSeed { id: "cal-475-linebaugh", name: ".475 Linebaugh", category: "handgun", aliases: &["475 Linebaugh"], metric: Some("12.1x36mmR") },
    CaliberSeed { id: "cal-480-ruger", name: ".480 Ruger", category: "handgun", aliases: &["480 Ruger"], metric: Some("12.1x33mmR") },
    CaliberSeed { id: "cal-50-ae", name: ".50 AE", category: "handgun", aliases: &["50 AE", ".50 Action Express", "50 Action Express"], metric: Some("12.7x33mmRB") },
    CaliberSeed { id: "cal-500-sw", name: ".500 S&W Magnum", category: "handgun", aliases: &["500 S&W", ".500 S&W", "500 Magnum", ".500 Mag"], metric: Some("12.7x41mmSR") },
    CaliberSeed { id: "cal-500-linebaugh", name: ".500 Linebaugh", category: "handgun", aliases: &["500 Linebaugh"], metric: Some("13x36mmR") },
    CaliberSeed { id: "cal-50-gi", name: ".50 GI", category: "handgun", aliases: &["50 GI", ".50 Guncrafter"], metric: Some("12.7x23mmRB") },

    // --- Centerfire Rifle (85) ---
    CaliberSeed { id: "cal-17-rem", name: ".17 Remington", category: "rifle", aliases: &["17 Rem", ".17 Rem"], metric: Some("4.4x45mm") },
    CaliberSeed { id: "cal-17-hornet", name: ".17 Hornet", category: "rifle", aliases: &["17 Hornet", ".17 Hornady Hornet"], metric: Some("4.4x34mmR") },
    CaliberSeed { id: "cal-204-ruger", name: ".204 Ruger", category: "rifle", aliases: &["204 Ruger", ".204"], metric: Some("5.2x47mm") },
    CaliberSeed { id: "cal-22-hornet", name: ".22 Hornet", category: "rifle", aliases: &["22 Hornet", "5.6x35mmR"], metric: Some("5.6x35mmR") },
    CaliberSeed { id: "cal-222-rem", name: ".222 Remington", category: "rifle", aliases: &["222 Rem", ".222 Rem", "222 Remington", "Triple Deuce"], metric: Some("5.7x43mm") },
    CaliberSeed { id: "cal-223-rem", name: ".223 Remington", category: "rifle", aliases: &["223", ".223", "223 Rem", ".223 Rem", "223 Remington"], metric: Some("5.56x45mm") },
    CaliberSeed { id: "cal-556-nato", name: "5.56x45mm NATO", category: "rifle", aliases: &["5.56", "5.56mm", "5.56 NATO", "5.56x45", "5.56x45mm", "556", "5.56/.223", ".223/5.56"], metric: Some("5.56x45mm") },
    CaliberSeed { id: "cal-223-wylde", name: ".223 Wylde", category: "rifle", aliases: &["223 Wylde"], metric: Some("5.56x45mm") },
    CaliberSeed { id: "cal-224-valk", name: ".224 Valkyrie", category: "rifle", aliases: &["224 Valkyrie", "224 Valk"], metric: Some("5.7x41mm") },
    CaliberSeed { id: "cal-22-250", name: ".22-250 Remington", category: "rifle", aliases: &["22-250", ".22-250", "22-250 Rem"], metric: Some("5.7x48mm") },
    CaliberSeed { id: "cal-220-swift", name: ".220 Swift", category: "rifle", aliases: &["220 Swift"], metric: Some("5.7x56mmSR") },
    CaliberSeed { id: "cal-22-arc", name: ".22 ARC", category: "rifle", aliases: &["22 ARC", "22 Advanced Rifle Cartridge"], metric: Some("5.7x39mm") },
    CaliberSeed { id: "cal-545x39", name: "5.45x39mm", category: "rifle", aliases: &["5.45x39", "5.45mm", "5.45 Soviet"], metric: Some("5.45x39mm") },
    CaliberSeed { id: "cal-243-win", name: ".243 Winchester", category: "rifle", aliases: &["243 Win", ".243 Win", "243", ".243"], metric: Some("6.2x52mm") },
    CaliberSeed { id: "cal-6mm-arc", name: "6mm ARC", category: "rifle", aliases: &["6 ARC", "6mm Advanced Rifle Cartridge"], metric: Some("6x38mm") },
    CaliberSeed { id: "cal-6mm-cm", name: "6mm Creedmoor", category: "rifle", aliases: &["6mm CM", "6 Creedmoor", "6 CM"], metric: Some("6x49mm") },
    CaliberSeed { id: "cal-6mm-gt", name: "6mm GT", category: "rifle", aliases: &["6 GT", "6mm Gay Tiger"], metric: Some("6x44mm") },
    CaliberSeed { id: "cal-6mm-br", name: "6mm BR", category: "rifle", aliases: &["6mm BR Norma", "6mm Benchrest", "6BR"], metric: Some("6x39mm") },
    CaliberSeed { id: "cal-6mm-dasher", name: "6mm Dasher", category: "rifle", aliases: &["6 Dasher"], metric: Some("6x40mm") },
    CaliberSeed { id: "cal-6mm-rem", name: "6mm Remington", category: "rifle", aliases: &["6mm Rem", ".244 Remington"], metric: Some("6.2x57mm") },
    CaliberSeed { id: "cal-25-06", name: ".25-06 Remington", category: "rifle", aliases: &["25-06", ".25-06", "25-06 Rem"], metric: Some("6.5x63mm") },
    CaliberSeed { id: "cal-250-sav", name: ".250 Savage", category: "rifle", aliases: &["250 Savage", ".250-3000"], metric: Some("6.5x49mm") },
    CaliberSeed { id: "cal-257-rob", name: ".257 Roberts", category: "rifle", aliases: &["257 Roberts", ".257 Bob"], metric: Some("6.5x57mm") },
    CaliberSeed { id: "cal-257-wby", name: ".257 Weatherby Magnum", category: "rifle", aliases: &["257 Wby Mag", ".257 Weatherby"], metric: Some("6.5x65mmB") },
    CaliberSeed { id: "cal-65-grendel", name: "6.5mm Grendel", category: "rifle", aliases: &["6.5 Grendel", "6.5x39mm"], metric: Some("6.5x39mm") },
    CaliberSeed { id: "cal-65-cm", name: "6.5mm Creedmoor", category: "rifle", aliases: &["6.5 Creedmoor", "6.5 CM", "6.5mm CM", "6.5CM"], metric: Some("6.5x48mm") },
    CaliberSeed { id: "cal-65x55", name: "6.5x55mm Swedish", category: "rifle", aliases: &["6.5x55", "6.5 Swede", "6.5x55 SE"], metric: Some("6.5x55mm") },
    CaliberSeed { id: "cal-65-prc", name: "6.5 PRC", category: "rifle", aliases: &["6.5mm PRC", "6.5 Precision Rifle Cartridge"], metric: Some("6.5x51.5mm") },
    CaliberSeed { id: "cal-260-rem", name: ".260 Remington", category: "rifle", aliases: &["260 Rem", ".260 Rem", "260 Remington"], metric: Some("6.5x51mm") },
    CaliberSeed { id: "cal-65-284", name: "6.5-284 Norma", category: "rifle", aliases: &["6.5-284", "6.5-284 Win"], metric: Some("6.5x55mm") },
    CaliberSeed { id: "cal-65-300-wby", name: "6.5-300 Weatherby", category: "rifle", aliases: &["6.5-300 Wby Mag"], metric: Some("6.5x72mmB") },
    CaliberSeed { id: "cal-270-win", name: ".270 Winchester", category: "rifle", aliases: &["270 Win", ".270 Win", ".270", "270"], metric: Some("7x64mm") },
    CaliberSeed { id: "cal-270-wsm", name: ".270 WSM", category: "rifle", aliases: &["270 WSM", ".270 Win Short Mag"], metric: Some("7x53mm") },
    CaliberSeed { id: "cal-68-spc", name: "6.8mm SPC", category: "rifle", aliases: &["6.8 SPC", "6.8 SPC II", "6.8x43mm"], metric: Some("6.8x43mm") },
    CaliberSeed { id: "cal-68x51", name: "6.8x51mm (.277 SIG Fury)", category: "rifle", aliases: &["277 Fury", ".277 SIG Fury", "6.8x51", "6.8 Common Cartridge"], metric: Some("6.8x51mm") },
    CaliberSeed { id: "cal-7mm-08", name: "7mm-08 Remington", category: "rifle", aliases: &["7mm-08", "7mm-08 Rem"], metric: Some("7x51mm") },
    CaliberSeed { id: "cal-7x57", name: "7x57mm Mauser", category: "rifle", aliases: &["7x57", "7mm Mauser", ".275 Rigby"], metric: Some("7x57mm") },
    CaliberSeed { id: "cal-280-rem", name: ".280 Remington", category: "rifle", aliases: &["280 Rem", ".280 Rem", "7mm Express"], metric: Some("7x64mm") },
    CaliberSeed { id: "cal-280-ai", name: ".280 Ackley Improved", category: "rifle", aliases: &["280 AI", ".280 AI"], metric: Some("7x64mm") },
    CaliberSeed { id: "cal-7mm-rm", name: "7mm Remington Magnum", category: "rifle", aliases: &["7mm Rem Mag", "7mm Mag", "7RM"], metric: Some("7x64mmB") },
    CaliberSeed { id: "cal-7mm-prc", name: "7mm PRC", category: "rifle", aliases: &["7 PRC", "7mm Precision Rifle Cartridge"], metric: Some("7x58mm") },
    CaliberSeed { id: "cal-7mm-wsm", name: "7mm WSM", category: "rifle", aliases: &["7 WSM", "7mm Win Short Mag"], metric: Some("7x53mm") },
    CaliberSeed { id: "cal-7mm-stw", name: "7mm STW", category: "rifle", aliases: &["7mm Shooting Times Westerner"], metric: Some("7x72mmB") },
    CaliberSeed { id: "cal-7mm-rum", name: "7mm Remington Ultra Mag", category: "rifle", aliases: &["7mm RUM", "7 RUM"], metric: Some("7x72mm") },
    CaliberSeed { id: "cal-284-win", name: ".284 Winchester", category: "rifle", aliases: &["284 Win", ".284 Win"], metric: Some("7x55mm") },
    CaliberSeed { id: "cal-30-carbine", name: ".30 Carbine", category: "rifle", aliases: &["30 Carbine", "7.62x33mm"], metric: Some("7.62x33mm") },
    CaliberSeed { id: "cal-300-blk", name: ".300 AAC Blackout", category: "rifle", aliases: &["300 BLK", ".300 BLK", "300 Blackout", ".300 Blackout", "7.62x35mm"], metric: Some("7.62x35mm") },
    CaliberSeed { id: "cal-762x39", name: "7.62x39mm", category: "rifle", aliases: &["7.62x39", "7.62 Soviet", "7.62 AK", "7.62mmx39"], metric: Some("7.62x39mm") },
    CaliberSeed { id: "cal-30-30", name: ".30-30 Winchester", category: "rifle", aliases: &["30-30", ".30-30", "30-30 Win", ".30 WCF"], metric: Some("7.62x51mmR") },
    CaliberSeed { id: "cal-308-win", name: ".308 Winchester", category: "rifle", aliases: &["308", ".308", "308 Win", ".308 Win", "308 Winchester"], metric: Some("7.62x51mm") },
    CaliberSeed { id: "cal-762x51", name: "7.62x51mm NATO", category: "rifle", aliases: &["7.62 NATO", "7.62x51", "7.62x51mm", "7.62/.308"], metric: Some("7.62x51mm") },
    CaliberSeed { id: "cal-30-06", name: ".30-06 Springfield", category: "rifle", aliases: &["30-06", ".30-06", "30-06 Sprg", "7.62x63mm"], metric: Some("7.62x63mm") },
    CaliberSeed { id: "cal-300-sav", name: ".300 Savage", category: "rifle", aliases: &["300 Savage", ".300 Sav"], metric: Some("7.62x47mm") },
    CaliberSeed { id: "cal-762x54r", name: "7.62x54mmR", category: "rifle", aliases: &["7.62x54R", "7.62x54", "7.62 Mosin"], metric: Some("7.62x54mmR") },
    CaliberSeed { id: "cal-303-brit", name: ".303 British", category: "rifle", aliases: &["303 British", ".303 Brit", "7.7x56mmR"], metric: Some("7.7x56mmR") },
    CaliberSeed { id: "cal-300-wsm", name: ".300 WSM", category: "rifle", aliases: &["300 WSM", ".300 Win Short Mag"], metric: Some("7.62x53mm") },
    CaliberSeed { id: "cal-300-wm", name: ".300 Winchester Magnum", category: "rifle", aliases: &["300 Win Mag", ".300 Win Mag", "300 WM", ".300 WM"], metric: Some("7.62x67mmB") },
    CaliberSeed { id: "cal-300-prc", name: ".300 PRC", category: "rifle", aliases: &["300 PRC", ".300 Precision Rifle Cartridge"], metric: Some("7.62x65mm") },
    CaliberSeed { id: "cal-300-nm", name: ".300 Norma Magnum", category: "rifle", aliases: &["300 Norma", "300 NM", ".300 NM"], metric: Some("7.62x63.3mm") },
    CaliberSeed { id: "cal-300-wby", name: ".300 Weatherby Magnum", category: "rifle", aliases: &["300 Wby Mag", ".300 Weatherby"], metric: Some("7.62x72mmB") },
    CaliberSeed { id: "cal-300-rum", name: ".300 RUM", category: "rifle", aliases: &["300 RUM", ".300 Remington Ultra Mag"], metric: Some("7.62x72mm") },
    CaliberSeed { id: "cal-30-378", name: ".30-378 Weatherby", category: "rifle", aliases: &["30-378 Wby"], metric: Some("7.62x74mmB") },
    CaliberSeed { id: "cal-8mm-mauser", name: "7.92x57mm Mauser", category: "rifle", aliases: &["8mm Mauser", "7.92x57", "8x57mm IS", "8x57 Mauser"], metric: Some("7.92x57mm") },
    CaliberSeed { id: "cal-338-fed", name: ".338 Federal", category: "rifle", aliases: &["338 Federal", "338 Fed"], metric: Some("8.6x51mm") },
    CaliberSeed { id: "cal-338-wm", name: ".338 Winchester Magnum", category: "rifle", aliases: &["338 Win Mag", ".338 Win Mag", "338 WM"], metric: Some("8.6x64mmB") },
    CaliberSeed { id: "cal-338-lm", name: ".338 Lapua Magnum", category: "rifle", aliases: &["338 Lapua", ".338 Lapua", "338 LM", "8.6x70mm"], metric: Some("8.6x70mm") },
    CaliberSeed { id: "cal-338-nm", name: ".338 Norma Magnum", category: "rifle", aliases: &["338 Norma", "338 NM"], metric: Some("8.6x63.3mm") },
    CaliberSeed { id: "cal-350-legend", name: ".350 Legend", category: "rifle", aliases: &["350 Legend", "350 Leg"], metric: Some("9x43mm") },
    CaliberSeed { id: "cal-35-rem", name: ".35 Remington", category: "rifle", aliases: &["35 Rem", ".35 Rem"], metric: Some("9x49mm") },
    CaliberSeed { id: "cal-35-whelen", name: ".35 Whelen", category: "rifle", aliases: &["35 Whelen"], metric: Some("9x63mm") },
    CaliberSeed { id: "cal-358-win", name: ".358 Winchester", category: "rifle", aliases: &["358 Win", ".358 Win"], metric: Some("9.1x51mm") },
    CaliberSeed { id: "cal-360-buck", name: ".360 Buckhammer", category: "rifle", aliases: &["360 Buckhammer", "360 BHMR"], metric: Some("9.1x46mmR") },
    CaliberSeed { id: "cal-375-hh", name: ".375 H&H Magnum", category: "rifle", aliases: &["375 H&H", ".375 H&H", "375 Holland & Holland"], metric: Some("9.5x72mmB") },
    CaliberSeed { id: "cal-375-ruger", name: ".375 Ruger", category: "rifle", aliases: &["375 Ruger"], metric: Some("9.5x65mm") },
    CaliberSeed { id: "cal-375-ct", name: ".375 CheyTac", category: "rifle", aliases: &["375 CheyTac", "375 CT"], metric: Some("9.5x77mm") },
    CaliberSeed { id: "cal-400-legend", name: ".400 Legend", category: "rifle", aliases: &["400 Legend"], metric: Some("10.2x42mm") },
    CaliberSeed { id: "cal-408-ct", name: ".408 CheyTac", category: "rifle", aliases: &["408 CheyTac", "408 CT"], metric: Some("10.4x77mm") },
    CaliberSeed { id: "cal-416-rigby", name: ".416 Rigby", category: "rifle", aliases: &["416 Rigby"], metric: Some("10.6x74mm") },
    CaliberSeed { id: "cal-416-barrett", name: ".416 Barrett", category: "rifle", aliases: &["416 Barrett"], metric: Some("10.6x83mm") },
    CaliberSeed { id: "cal-444-marlin", name: ".444 Marlin", category: "rifle", aliases: &["444 Marlin"], metric: Some("10.9x56mmR") },
    CaliberSeed { id: "cal-450-bm", name: ".450 Bushmaster", category: "rifle", aliases: &["450 Bushmaster", "450 BM"], metric: Some("11.5x43mm") },
    CaliberSeed { id: "cal-458-socom", name: ".458 SOCOM", category: "rifle", aliases: &["458 SOCOM"], metric: Some("11.6x40mm") },
    CaliberSeed { id: "cal-45-70", name: ".45-70 Government", category: "rifle", aliases: &["45-70", ".45-70", "45-70 Govt", ".45-70 Govt"], metric: Some("11.6x53mmR") },
    CaliberSeed { id: "cal-458-wm", name: ".458 Winchester Magnum", category: "rifle", aliases: &["458 Win Mag", ".458 Win Mag"], metric: Some("11.6x64mmB") },
    CaliberSeed { id: "cal-50-beowulf", name: ".50 Beowulf", category: "rifle", aliases: &["50 Beowulf", "12.7x42mm"], metric: Some("12.7x42mm") },
    CaliberSeed { id: "cal-50-bmg", name: ".50 BMG", category: "rifle", aliases: &["50 BMG", ".50 Cal", "50 Cal", "12.7x99mm", "12.7x99mm NATO"], metric: Some("12.7x99mm") },

    // --- Shotgun Gauges & Chambers (10) ---
    CaliberSeed { id: "cal-10ga-35", name: "10 Gauge (3.5\")", category: "shotgun", aliases: &["10ga", "10 ga", "10 Gauge", "10G"], metric: Some("19.7x89mm") },
    CaliberSeed { id: "cal-12ga-275", name: "12 Gauge (2.75\")", category: "shotgun", aliases: &["12ga 2.75", "12 Gauge 2-3/4"], metric: Some("18.5x70mm") },
    CaliberSeed { id: "cal-12ga-3", name: "12 Gauge (3\")", category: "shotgun", aliases: &["12ga", "12 ga", "12 Gauge", "12G", "12 GA", "12ga 3\"", "12 Gauge (2.75\" / 3\")"], metric: Some("18.5x76mm") },
    CaliberSeed { id: "cal-12ga-35", name: "12 Gauge (3.5\")", category: "shotgun", aliases: &["12ga 3.5", "12ga Super Mag", "12 Gauge (2.75\" / 3\" / 3.5\")"], metric: Some("18.5x89mm") },
    CaliberSeed { id: "cal-16ga", name: "16 Gauge (2.75\")", category: "shotgun", aliases: &["16ga", "16 ga", "16 Gauge", "16G"], metric: Some("16.8x70mm") },
    CaliberSeed { id: "cal-20ga-275", name: "20 Gauge (2.75\")", category: "shotgun", aliases: &["20ga 2.75", "20 Gauge 2-3/4"], metric: Some("15.6x70mm") },
    CaliberSeed { id: "cal-20ga-3", name: "20 Gauge (3\")", category: "shotgun", aliases: &["20ga", "20 ga", "20 Gauge", "20G", "20 GA", "20 Gauge (2.75\" / 3\")"], metric: Some("15.6x76mm") },
    CaliberSeed { id: "cal-28ga", name: "28 Gauge (2.75\" / 3\")", category: "shotgun", aliases: &["28ga", "28 ga", "28 Gauge", "28G"], metric: Some("14.0x70mm") },
    CaliberSeed { id: "cal-410-25", name: ".410 Bore (2.5\")", category: "shotgun", aliases: &["410 2.5", ".410 2.5\""], metric: Some("10.4x65mm") },
    CaliberSeed { id: "cal-410-3", name: ".410 Bore (2.5\" / 3\")", category: "shotgun", aliases: &["410", ".410", ".410 Bore", "410 Bore", "410ga", ".410 ga"], metric: Some("10.4x76mm") },

    // --- Muzzleloader / Black Powder (6) ---
    CaliberSeed { id: "cal-32-bp", name: ".32 Cal BP", category: "muzzleloader", aliases: &["32 BP", ".32 Muzzleloader"], metric: Some("8.1mm") },
    CaliberSeed { id: "cal-36-bp", name: ".36 Cal BP", category: "muzzleloader", aliases: &["36 BP", ".36 Muzzleloader"], metric: Some("9.1mm") },
    CaliberSeed { id: "cal-45-ml", name: ".45 Cal Muzzleloader", category: "muzzleloader", aliases: &["45 ML", ".45 BP", ".45 Muzzleloader"], metric: Some("11.4mm") },
    CaliberSeed { id: "cal-50-ml", name: ".50 Cal Muzzleloader", category: "muzzleloader", aliases: &["50 ML", ".50 BP", ".50 Muzzleloader", "50 Cal Inline"], metric: Some("12.7mm") },
    CaliberSeed { id: "cal-54-ml", name: ".54 Cal Muzzleloader", category: "muzzleloader", aliases: &["54 ML", ".54 BP", ".54 Muzzleloader"], metric: Some("13.7mm") },
    CaliberSeed { id: "cal-58-ml", name: ".58 Cal Muzzleloader", category: "muzzleloader", aliases: &["58 ML", ".58 BP", ".58 Muzzleloader"], metric: Some("14.7mm") },

    // --- Airgun / Training / Less-Lethal (10) ---
    CaliberSeed { id: "cal-177-air", name: ".177 Pellet/BB", category: "airgun", aliases: &["177", ".177", "4.5mm BB", "4.5mm Pellet"], metric: Some("4.5mm") },
    CaliberSeed { id: "cal-22-air", name: ".22 Air Pellet", category: "airgun", aliases: &["22 Pellet", "5.5mm Pellet"], metric: Some("5.5mm") },
    CaliberSeed { id: "cal-25-air", name: ".25 Air Pellet", category: "airgun", aliases: &["25 Pellet", "6.35mm Pellet"], metric: Some("6.35mm") },
    CaliberSeed { id: "cal-30-air", name: ".30 Air Pellet", category: "airgun", aliases: &["30 Pellet", "7.62mm Pellet"], metric: Some("7.62mm") },
    CaliberSeed { id: "cal-37mm-ll", name: "37mm Less-Lethal", category: "less_lethal", aliases: &["37mm", "37mm Gas", "37mm Launcher"], metric: Some("37mm") },
    CaliberSeed { id: "cal-40mm-ll", name: "40mm Low-Velocity (40x46mm)", category: "less_lethal", aliases: &["40mm", "40x46mm", "40mm Less-Lethal", "40mm Sponge"], metric: Some("40x46mm") },
    CaliberSeed { id: "cal-68-pb", name: ".68 Cal PepperBall", category: "less_lethal", aliases: &["68 Cal", ".68 PepperBall", "PepperBall"], metric: Some("17.3mm") },
    CaliberSeed { id: "cal-9mm-sim", name: "9mm Simunition FX / UTM", category: "less_lethal", aliases: &["9mm Sim", "9mm FX", "9mm UTM", "Simunition 9mm"], metric: Some("9mm FX") },
    CaliberSeed { id: "cal-556-sim", name: "5.56mm Simunition FX / UTM", category: "less_lethal", aliases: &["5.56 Sim", "5.56 FX", "5.56 UTM", "UTM 5.56"], metric: Some("5.56mm FX") },
    CaliberSeed { id: "cal-laser-trn", name: "Laser Training Insert", category: "less_lethal", aliases: &["Laser", "Dry Fire Laser", "SIRT"], metric: None },

    // --- Crossbow Bolt Specs (6) ---
    CaliberSeed { id: "cal-xbow-16", name: "16\" Crossbow Bolt", category: "crossbow", aliases: &["16 in Bolt", "16\" Bolt", "16in Crossbow"], metric: Some("406mm") },
    CaliberSeed { id: "cal-xbow-18", name: "18\" Crossbow Bolt", category: "crossbow", aliases: &["18 in Bolt", "18\" Bolt", "18in Crossbow"], metric: Some("457mm") },
    CaliberSeed { id: "cal-xbow-20", name: "20\" Crossbow Bolt", category: "crossbow", aliases: &["20 in Bolt", "20\" Bolt", "20in Crossbow"], metric: Some("508mm") },
    CaliberSeed { id: "cal-xbow-22", name: "22\" Crossbow Bolt", category: "crossbow", aliases: &["22 in Bolt", "22\" Bolt", "22in Crossbow"], metric: Some("559mm") },
    CaliberSeed { id: "cal-xbow-ravin", name: "Ravin R-Series Clip-On Bolt", category: "crossbow", aliases: &["Ravin Bolt", "20\" Ravin", "Ravin Clip-On"], metric: Some("508mm") },
    CaliberSeed { id: "cal-xbow-micro", name: "Micro-Diameter Crossbow Bolt", category: "crossbow", aliases: &["Micro Bolt", "Micro-Diameter Bolt", "TenPoint CenterPunch"], metric: Some("508mm") },
];

// ============================================================================
// 2. MANUFACTURERS CATALOG (200+ UNIQUE ENTRIES)
// ============================================================================

const MANUFACTURER_SEEDS: &[ManufacturerSeed] = &[
    // --- Firearms — LE, Tactical & Commercial (90) ---
    ManufacturerSeed { id: "mfr-aero", name: "Aero Precision", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-anderson", name: "Anderson Manufacturing", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-armalite", name: "ArmaLite", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-auto-ord", name: "Auto-Ordnance", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-barrett", name: "Barrett", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-bcm", name: "BCM (Bravo Company)", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-benelli", name: "Benelli", category: "firearms", country: Some("Italy") },
    ManufacturerSeed { id: "mfr-beretta", name: "Beretta", category: "firearms", country: Some("Italy") },
    ManufacturerSeed { id: "mfr-bergara", name: "Bergara", category: "firearms", country: Some("Spain") },
    ManufacturerSeed { id: "mfr-bersa", name: "Bersa", category: "firearms", country: Some("Argentina") },
    ManufacturerSeed { id: "mfr-bt", name: "B&T (Brügger & Thomet)", category: "firearms", country: Some("Switzerland") },
    ManufacturerSeed { id: "mfr-browning", name: "Browning", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-bushmaster", name: "Bushmaster", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-canik", name: "Canik", category: "firearms", country: Some("Turkey") },
    ManufacturerSeed { id: "mfr-century", name: "Century Arms", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-charter", name: "Charter Arms", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-chiappa", name: "Chiappa", category: "firearms", country: Some("Italy") },
    ManufacturerSeed { id: "mfr-christensen", name: "Christensen Arms", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-cmmg", name: "CMMG", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-colt", name: "Colt", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-cooper", name: "Cooper Firearms", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-cva", name: "CVA (Connecticut Valley Arms)", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-cz", name: "CZ (Česká Zbrojovka)", category: "firearms", country: Some("Czech Republic") },
    ManufacturerSeed { id: "mfr-dd", name: "Daniel Defense", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-desert-tech", name: "Desert Tech", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-diamondback", name: "Diamondback", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-dpms", name: "DPMS", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-fabarm", name: "Fabarm", category: "firearms", country: Some("Italy") },
    ManufacturerSeed { id: "mfr-fime", name: "FIME Group", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-fn", name: "FN (Fabrique Nationale)", category: "firearms", country: Some("Belgium") },
    ManufacturerSeed { id: "mfr-franchi", name: "Franchi", category: "firearms", country: Some("Italy") },
    ManufacturerSeed { id: "mfr-geissele", name: "Geissele Automatics", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-glock", name: "Glock", category: "firearms", country: Some("Austria") },
    ManufacturerSeed { id: "mfr-hk", name: "Heckler & Koch (H&K)", category: "firearms", country: Some("Germany") },
    ManufacturerSeed { id: "mfr-henry", name: "Henry Repeating Arms", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-heritage", name: "Heritage Manufacturing", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-hipoint", name: "Hi-Point", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-howa", name: "Howa", category: "firearms", country: Some("Japan") },
    ManufacturerSeed { id: "mfr-iwi", name: "IWI (Israel Weapon Industries)", category: "firearms", country: Some("Israel") },
    ManufacturerSeed { id: "mfr-keltec", name: "Kel-Tec", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-kimber", name: "Kimber", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-kac", name: "Knight's Armament (KAC)", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-kriss", name: "Kriss USA", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-larue", name: "LaRue Tactical", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-lmt", name: "Lewis Machine & Tool (LMT)", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-lwrc", name: "LWRC International", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-magnum-res", name: "Magnum Research", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-marlin", name: "Marlin", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-mpa", name: "MasterPiece Arms", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-mauser", name: "Mauser", category: "firearms", country: Some("Germany") },
    ManufacturerSeed { id: "mfr-mossberg", name: "Mossberg", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-nighthawk", name: "Nighthawk Custom", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-norinco", name: "Norinco", category: "firearms", country: Some("China") },
    ManufacturerSeed { id: "mfr-noveske", name: "Noveske", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-psa", name: "Palmetto State Armory (PSA)", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-pof", name: "POF-USA", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-pws", name: "Primary Weapons Systems (PWS)", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-qllc", name: "Q LLC", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-radian", name: "Radian Weapons", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-remington", name: "Remington", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-ria", name: "Rock Island Armory", category: "firearms", country: Some("Philippines") },
    ManufacturerSeed { id: "mfr-rra", name: "Rock River Arms", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-rossi", name: "Rossi", category: "firearms", country: Some("Brazil") },
    ManufacturerSeed { id: "mfr-ruger", name: "Ruger", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-sako", name: "Sako", category: "firearms", country: Some("Finland") },
    ManufacturerSeed { id: "mfr-savage", name: "Savage Arms", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-seekins", name: "Seekins Precision", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-shadow", name: "Shadow Systems", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-sig", name: "SIG Sauer", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-sw", name: "Smith & Wesson", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-solgw", name: "Sons of Liberty Gun Works (SOLGW)", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-springfield", name: "Springfield Armory", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-staccato", name: "Staccato", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-steyr", name: "Steyr Arms", category: "firearms", country: Some("Austria") },
    ManufacturerSeed { id: "mfr-stoeger", name: "Stoeger", category: "firearms", country: Some("Turkey") },
    ManufacturerSeed { id: "mfr-taurus", name: "Taurus", category: "firearms", country: Some("Brazil") },
    ManufacturerSeed { id: "mfr-tc", name: "Thompson/Center", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-tikka", name: "Tikka", category: "firearms", country: Some("Finland") },
    ManufacturerSeed { id: "mfr-traditions", name: "Traditions", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-troy", name: "Troy Industries", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-uberti", name: "Uberti", category: "firearms", country: Some("Italy") },
    ManufacturerSeed { id: "mfr-walther", name: "Walther", category: "firearms", country: Some("Germany") },
    ManufacturerSeed { id: "mfr-weatherby", name: "Weatherby", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-wilson", name: "Wilson Combat", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-winchester", name: "Winchester", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-windham", name: "Windham Weaponry", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-zastava", name: "Zastava", category: "firearms", country: Some("Serbia") },
    ManufacturerSeed { id: "mfr-zev", name: "ZEV Technologies", category: "firearms", country: Some("USA") },
    ManufacturerSeed { id: "mfr-cmp", name: "Springfield Armory (USGI)", category: "firearms", country: Some("USA") },

    // --- Less-Lethal & Specialty (6) ---
    ManufacturerSeed { id: "mfr-deftech", name: "Defense Technology (Safariland)", category: "less_lethal", country: Some("USA") },
    ManufacturerSeed { id: "mfr-penn-arms", name: "Penn Arms", category: "less_lethal", country: Some("USA") },
    ManufacturerSeed { id: "mfr-cts", name: "Combined Tactical Systems (CTS)", category: "less_lethal", country: Some("USA") },
    ManufacturerSeed { id: "mfr-pepperball", name: "PepperBall", category: "less_lethal", country: Some("USA") },
    ManufacturerSeed { id: "mfr-byrna", name: "Byrna", category: "less_lethal", country: Some("USA") },
    ManufacturerSeed { id: "mfr-axon", name: "Axon (TASER)", category: "less_lethal", country: Some("USA") },

    // --- Optics, Sights & Weapon Lights (24) ---
    ManufacturerSeed { id: "mfr-aimpoint", name: "Aimpoint", category: "optics", country: Some("Sweden") },
    ManufacturerSeed { id: "mfr-trijicon", name: "Trijicon", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-eotech", name: "EOTech", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-leupold", name: "Leupold", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-vortex", name: "Vortex Optics", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-nightforce", name: "Nightforce", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-holosun", name: "Holosun", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-sig-eo", name: "SIG Electro-Optics", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-steiner", name: "Steiner", category: "optics", country: Some("Germany") },
    ManufacturerSeed { id: "mfr-kahles", name: "Kahles", category: "optics", country: Some("Austria") },
    ManufacturerSeed { id: "mfr-sb", name: "Schmidt & Bender", category: "optics", country: Some("Germany") },
    ManufacturerSeed { id: "mfr-swarovski", name: "Swarovski", category: "optics", country: Some("Austria") },
    ManufacturerSeed { id: "mfr-bushnell", name: "Bushnell", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-burris", name: "Burris", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-primary-arms", name: "Primary Arms", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-athlon", name: "Athlon Optics", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-maven", name: "Maven", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-pulsar", name: "Pulsar (Thermal)", category: "optics", country: Some("Lithuania") },
    ManufacturerSeed { id: "mfr-flir", name: "FLIR", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-l3harris", name: "L3Harris", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-surefire", name: "SureFire", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-streamlight", name: "Streamlight", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-modlite", name: "Modlite", category: "optics", country: Some("USA") },
    ManufacturerSeed { id: "mfr-cloud-def", name: "Cloud Defensive", category: "optics", country: Some("USA") },

    // --- Suppressors (10) ---
    ManufacturerSeed { id: "mfr-silencerco", name: "SilencerCo", category: "suppressors", country: Some("USA") },
    ManufacturerSeed { id: "mfr-deadair", name: "Dead Air", category: "suppressors", country: Some("USA") },
    ManufacturerSeed { id: "mfr-rugged", name: "Rugged Suppressors", category: "suppressors", country: Some("USA") },
    ManufacturerSeed { id: "mfr-surefire-sup", name: "SureFire Suppressors", category: "suppressors", country: Some("USA") },
    ManufacturerSeed { id: "mfr-huxwrx", name: "HUXWRX (OSS)", category: "suppressors", country: Some("USA") },
    ManufacturerSeed { id: "mfr-ocl", name: "Otter Creek Labs", category: "suppressors", country: Some("USA") },
    ManufacturerSeed { id: "mfr-yhm", name: "Yankee Hill Machine (YHM)", category: "suppressors", country: Some("USA") },
    ManufacturerSeed { id: "mfr-griffin", name: "Griffin Armament", category: "suppressors", country: Some("USA") },
    ManufacturerSeed { id: "mfr-bt-sup", name: "B&T Suppressors", category: "suppressors", country: Some("Switzerland") },
    ManufacturerSeed { id: "mfr-tbac", name: "Thunder Beast Arms (TBAC)", category: "suppressors", country: Some("USA") },

    // --- Aftermarket Armorer Parts (15) ---
    ManufacturerSeed { id: "mfr-timney", name: "Timney Triggers", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-triggertech", name: "TriggerTech", category: "parts", country: Some("Canada") },
    ManufacturerSeed { id: "mfr-apex", name: "Apex Tactical", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-magpul", name: "Magpul", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-b5", name: "B5 Systems", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-vltor", name: "VLTOR", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-jp", name: "JP Enterprises", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-criterion", name: "Criterion Barrels", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-proof", name: "Proof Research", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-faxon", name: "Faxon Firearms", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-ba", name: "Ballistic Advantage", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-sprinco", name: "Sprinco", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-alg", name: "ALG Defense", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-badger", name: "Badger Ordnance", category: "parts", country: Some("USA") },
    ManufacturerSeed { id: "mfr-forward-ctrl", name: "Forward Controls Design", category: "parts", country: Some("USA") },

    // --- Crossbows & Archery (14) ---
    ManufacturerSeed { id: "mfr-ravin", name: "Ravin Crossbows", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-tenpoint", name: "TenPoint Crossbow Technologies", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-wicked-ridge", name: "Wicked Ridge", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-excalibur", name: "Excalibur Crossbow", category: "crossbows", country: Some("Canada") },
    ManufacturerSeed { id: "mfr-barnett", name: "Barnett", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-centerpoint", name: "CenterPoint", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-killer-inst", name: "Killer Instinct", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-bearx", name: "BearX", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-horton", name: "Horton", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-mission", name: "Mission Crossbows", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-scorpyd", name: "Scorpyd", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-mathews", name: "Mathews", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-hoyt", name: "Hoyt", category: "crossbows", country: Some("USA") },
    ManufacturerSeed { id: "mfr-pse", name: "PSE Archery", category: "crossbows", country: Some("USA") },

    // --- Marksman, Tactical & Field Knives (23) ---
    ManufacturerSeed { id: "mfr-benchmade", name: "Benchmade", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-spyderco", name: "Spyderco", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-tops", name: "TOPS Knives", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-toor", name: "Toor Knives", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-spartan", name: "Spartan Blades", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-coldsteel", name: "Cold Steel", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-gerber", name: "Gerber Gear", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-kershaw", name: "Kershaw", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-zt", name: "Zero Tolerance (ZT)", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-buck", name: "Buck Knives", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-case", name: "Case XX", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-esee", name: "ESEE Knives", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-kabar", name: "KA-BAR", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-ontario", name: "Ontario Knife Company", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-microtech", name: "Microtech", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-crk", name: "Chris Reeve Knives", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-hinderer", name: "Hinderer Knives", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-barkriver", name: "Bark River Knives", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-mora", name: "Morakniv", category: "knives", country: Some("Sweden") },
    ManufacturerSeed { id: "mfr-crkt", name: "CRKT", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-sog", name: "SOG Specialty Knives", category: "knives", country: Some("USA") },
    ManufacturerSeed { id: "mfr-victorinox", name: "Victorinox", category: "knives", country: Some("Switzerland") },
    ManufacturerSeed { id: "mfr-leatherman", name: "Leatherman", category: "knives", country: Some("USA") },

    // --- Ammunition Manufacturers (18) ---
    ManufacturerSeed { id: "mfr-federal", name: "Federal Premium", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-win-ammo", name: "Winchester Ammunition", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-rem-ammo", name: "Remington Ammunition", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-speer", name: "Speer (Gold Dot / Lawman)", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-hornady", name: "Hornady", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-cci", name: "CCI", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-blazer", name: "Blazer", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-fiocchi", name: "Fiocchi", category: "ammunition", country: Some("Italy") },
    ManufacturerSeed { id: "mfr-sb-ammo", name: "Sellier & Bellot", category: "ammunition", country: Some("Czech Republic") },
    ManufacturerSeed { id: "mfr-pmc", name: "PMC", category: "ammunition", country: Some("South Korea") },
    ManufacturerSeed { id: "mfr-magtech", name: "Magtech", category: "ammunition", country: Some("Brazil") },
    ManufacturerSeed { id: "mfr-barnes", name: "Barnes", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-nosler", name: "Nosler", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-lapua", name: "Lapua", category: "ammunition", country: Some("Finland") },
    ManufacturerSeed { id: "mfr-norma", name: "Norma", category: "ammunition", country: Some("Sweden") },
    ManufacturerSeed { id: "mfr-blackhills", name: "Black Hills Ammunition", category: "ammunition", country: Some("USA") },
    ManufacturerSeed { id: "mfr-aguila", name: "Aguila", category: "ammunition", country: Some("Mexico") },
    ManufacturerSeed { id: "mfr-lakecity", name: "Lake City (Olin)", category: "ammunition", country: Some("USA") },
];

// ============================================================================
// 3. EXHAUSTIVE BOM BLUEPRINTS (63 PLATFORMS — 19 CORE + 44 PHASE 2)
// ============================================================================

const AR15_DI_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "AR15-UPR-REC-001", parent_part_code: None, subsystem: "Upper Receiver", display_name: "Stripped Upper Receiver", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "7075-T6 forged. Inspect cam pin track and dry-film lube wear." },
    BlueprintNodeSeed { part_code: "AR15-UPR-EPC-002", parent_part_code: Some("AR15-UPR-REC-001"), subsystem: "Upper Receiver", display_name: "Ejection Port Cover Assembly (Door/Rod/Spring/C-Clip)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify positive detent latch tension and full spring-open on bolt release." },
    BlueprintNodeSeed { part_code: "AR15-UPR-FAD-003", parent_part_code: Some("AR15-UPR-REC-001"), subsystem: "Upper Receiver", display_name: "Forward Assist Assembly (Plunger/Spring/Roll Pin)", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Confirm pawl engages carrier serrations without binding; roll pin flush." },
    BlueprintNodeSeed { part_code: "AR15-UPR-CHG-004", parent_part_code: Some("AR15-UPR-REC-001"), subsystem: "Upper Receiver", display_name: "Charging Handle (Body/Latch/Spring/Pin)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect shaft for bow/twist and latch hook wear against receiver notch." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BBL-001", parent_part_code: Some("AR15-UPR-REC-001"), subsystem: "Barrel & Gas System", display_name: "Barrel & Extension (Feed Ramps / Chamber)", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify 5.56 NATO GO/NO-GO/FIELD headspace & throat erosion gauge every 5,000 rds." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BBL-002", parent_part_code: Some("AR15-UPR-BBL-001"), subsystem: "Barrel & Gas System", display_name: "Barrel Nut", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Apply Aeroshell 33MS/64 grease; torque 35–80 ft-lbs (season threads 3x)." },
    BlueprintNodeSeed { part_code: "AR15-UPR-GAS-003", parent_part_code: Some("AR15-UPR-BBL-001"), subsystem: "Barrel & Gas System", display_name: "Gas Block (Low-Profile / FSB / Adjustable)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect for carbon leakage. Set screws Rocksett/red Loctite or taper pinned." },
    BlueprintNodeSeed { part_code: "AR15-UPR-GAS-004", parent_part_code: Some("AR15-UPR-GAS-003"), subsystem: "Barrel & Gas System", display_name: "Gas Tube & Roll Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check alignment inside carrier key; inspect mushroomed tip for wear." },
    BlueprintNodeSeed { part_code: "AR15-UPR-HGD-005", parent_part_code: Some("AR15-UPR-REC-001"), subsystem: "Barrel & Gas System", display_name: "Handguard / Rail System (M-LOK / Picatinny)", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify anti-rotation tabs and cross-bolt torque (per OEM spec, typ. 35–45 in-lbs)." },
    BlueprintNodeSeed { part_code: "AR15-UPR-MUZ-006", parent_part_code: Some("AR15-UPR-BBL-001"), subsystem: "Barrel & Gas System", display_name: "Muzzle Device & Crush Washer / Shims", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Torque 15–20 ft-lbs. Use precision shims + Rocksett (never crush washer) for suppressor mounts." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-001", parent_part_code: Some("AR15-UPR-REC-001"), subsystem: "Bolt Carrier Group", display_name: "Bolt Carrier", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(20000), service_interval_days: None, armorer_spec_notes: "M16 full-auto profile preferred. Inspect three-bore interior for scoring." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-002", parent_part_code: Some("AR15-UPR-BCG-001"), subsystem: "Bolt Carrier Group", display_name: "Gas Key & Staked Screws (2)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Torque Grade-8 screws to 50–58 in-lbs and verify deep MOACKS side-staking." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-003", parent_part_code: Some("AR15-UPR-BCG-001"), subsystem: "Bolt Carrier Group", display_name: "Bolt Body & Locking Lugs", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "C158/9310 MPI/HPT. Inspect cam pin hole and lugs adjacent to extractor for hairline cracks." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-004", parent_part_code: Some("AR15-UPR-BCG-003"), subsystem: "Bolt Carrier Group", display_name: "Gas Rings (Set of 3)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Perform standing-carrier compression test; replace set if carrier collapses under own weight." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-005", parent_part_code: Some("AR15-UPR-BCG-003"), subsystem: "Bolt Carrier Group", display_name: "Extractor", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect claw lip for chipping or brass build-up." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-006", parent_part_code: Some("AR15-UPR-BCG-005"), subsystem: "Bolt Carrier Group", display_name: "Extractor Spring, Insert & Crane O-Ring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Use 5-coil Sprinco/Colt gold spring with black insert; inspect rubber O-ring for brittleness." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-007", parent_part_code: Some("AR15-UPR-BCG-005"), subsystem: "Bolt Carrier Group", display_name: "Extractor Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify snug fit; replace if walking out or showing neck wear." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-008", parent_part_code: Some("AR15-UPR-BCG-003"), subsystem: "Bolt Carrier Group", display_name: "Ejector, Ejector Spring & Roll Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Verify crisp plunger travel and tension; flush-fit 1/16\" roll pin." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-009", parent_part_code: Some("AR15-UPR-BCG-001"), subsystem: "Bolt Carrier Group", display_name: "Cam Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Inspect flats for deep gouging/step wear; always reinstall in same orientation." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-010", parent_part_code: Some("AR15-UPR-BCG-001"), subsystem: "Bolt Carrier Group", display_name: "Firing Pin", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check protrusion gauge (0.028\"–0.036\"); inspect tip for pitting or cratering." },
    BlueprintNodeSeed { part_code: "AR15-UPR-BCG-011", parent_part_code: Some("AR15-UPR-BCG-001"), subsystem: "Bolt Carrier Group", display_name: "Firing Pin Retaining Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Inspect cotter legs for bends or cracks; replace if bent." },
    BlueprintNodeSeed { part_code: "AR15-LWR-REC-001", parent_part_code: None, subsystem: "Lower Receiver & Controls", display_name: "Stripped Lower Receiver", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized receiver. Inspect trigger/hammer pin holes for egging/elongation." },
    BlueprintNodeSeed { part_code: "AR15-LWR-CTL-002", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Lower Receiver & Controls", display_name: "Takedown & Pivot Pins w/ Detents & Springs", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Check positive detent capture and minimal upper/lower slop." },
    BlueprintNodeSeed { part_code: "AR15-LWR-CTL-003", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Lower Receiver & Controls", display_name: "Bolt Catch, Plunger, Spring & Roll Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify lock-back on empty magazine and crisp paddle release." },
    BlueprintNodeSeed { part_code: "AR15-LWR-CTL-004", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Lower Receiver & Controls", display_name: "Magazine Catch, Button & Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Threaded shaft flush with release button face; verify drop-free magazine release." },
    BlueprintNodeSeed { part_code: "AR15-LWR-CTL-005", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Lower Receiver & Controls", display_name: "Safety Selector (Standard/Ambi), Detent & Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Function check SAFE/SEMI (and AUTO if select-fire): hammer must NOT fall on SAFE." },
    BlueprintNodeSeed { part_code: "AR15-LWR-CTL-006", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Lower Receiver & Controls", display_name: "Trigger Guard & Roll Pin", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Support ears when driving roll pin to avoid ear fracture." },
    BlueprintNodeSeed { part_code: "AR15-LWR-CTL-007", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Lower Receiver & Controls", display_name: "Pistol Grip, Screw & Lock Washer", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Ensure safety detent spring is seated cleanly without kinking." },
    BlueprintNodeSeed { part_code: "AR15-LWR-FCG-001", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Fire Control Group", display_name: "Trigger & Trigger Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Mil-spec pull 5.5–8.5 lbs (or match 3.5–4.5 lbs). Verify sear engagement and reset." },
    BlueprintNodeSeed { part_code: "AR15-LWR-FCG-002", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Fire Control Group", display_name: "Hammer & Hammer Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify hammer spring legs rest atop trigger pin grooves (prevents pin walk)." },
    BlueprintNodeSeed { part_code: "AR15-LWR-FCG-003", parent_part_code: Some("AR15-LWR-FCG-001"), subsystem: "Fire Control Group", display_name: "Disconnector & Disconnector Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Wide base of disconnector spring MUST seat down into trigger channel. Check timing!" },
    BlueprintNodeSeed { part_code: "AR15-LWR-FCG-004", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Fire Control Group", display_name: "Trigger & Hammer Pins (0.154\")", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Inspect pin diameter (0.154\" mil-spec) and retention grooves." },
    BlueprintNodeSeed { part_code: "AR15-LWR-BUF-001", parent_part_code: Some("AR15-LWR-REC-001"), subsystem: "Buffer & Stock System", display_name: "Receiver Extension (Buffer Tube)", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "7075-T6 Mil-Spec; verify buffer retainer pin lip clearance." },
    BlueprintNodeSeed { part_code: "AR15-LWR-BUF-002", parent_part_code: Some("AR15-LWR-BUF-001"), subsystem: "Buffer & Stock System", display_name: "Buffer Weight (Carbine / H / H2 / H3)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Check bumper face for carrier-tail gouging or cracked roll pin." },
    BlueprintNodeSeed { part_code: "AR15-LWR-BUF-003", parent_part_code: Some("AR15-LWR-BUF-001"), subsystem: "Buffer & Stock System", display_name: "Action / Buffer Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Carbine free length min 10-1/16\", max 11-1/4\". Replace at 5,000 rds." },
    BlueprintNodeSeed { part_code: "AR15-LWR-BUF-004", parent_part_code: Some("AR15-LWR-BUF-001"), subsystem: "Buffer & Stock System", display_name: "Castle Nut (Staked) & End Plate", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Torque castle nut to 40 ft-lbs and stake end plate into two notches." },
    BlueprintNodeSeed { part_code: "AR15-LWR-BUF-005", parent_part_code: Some("AR15-LWR-BUF-001"), subsystem: "Buffer & Stock System", display_name: "Buttstock & QD Sling Mount", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify positive locking across all buffer tube adjustment detents." },
    BlueprintNodeSeed { part_code: "AR15-OPT-BUIS-001", parent_part_code: Some("AR15-UPR-HGD-005"), subsystem: "Sights & Attachments", display_name: "Front & Rear Iron Sights / BUIS", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Confirm zero (50/200 yd or 25m) and rail clamp torque (15–20 in-lbs)." },
    BlueprintNodeSeed { part_code: "AR15-OPT-PRI-002", parent_part_code: Some("AR15-UPR-REC-001"), subsystem: "Sights & Attachments", display_name: "Primary Optic & Mount", criticality: "OPTIC_ACCESSORY", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Witness-mark mount screws; replace battery annually." },
    BlueprintNodeSeed { part_code: "AR15-OPT-WML-003", parent_part_code: Some("AR15-UPR-HGD-005"), subsystem: "Sights & Attachments", display_name: "Weapon-Mounted Light & Pressure Switch", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Inspect battery corrosion, lens carbon fouling, and cable routing." },
    BlueprintNodeSeed { part_code: "AR15-OPT-SLG-004", parent_part_code: Some("AR15-LWR-BUF-005"), subsystem: "Sights & Attachments", display_name: "Two-Point Tactical Sling & Hardware", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Pull-test QD swivels and inspect webbing stitching." },
];

const AR15_PISTON_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "AR15P-UPR-REC-001", parent_part_code: None, subsystem: "Upper Receiver", display_name: "Monolithic / Reinforced Upper Receiver", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Inspect op-rod bushing bore and carrier-tilt wear pads." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-CHG-002", parent_part_code: Some("AR15P-UPR-REC-001"), subsystem: "Upper Receiver", display_name: "Charging Handle Assembly", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify smooth travel and positive latch engagement." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-BBL-001", parent_part_code: Some("AR15P-UPR-REC-001"), subsystem: "Barrel & Piston System", display_name: "Barrel & Extension", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Check 5.56 NATO headspace and gas port erosion." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-PST-002", parent_part_code: Some("AR15P-UPR-BBL-001"), subsystem: "Barrel & Piston System", display_name: "Gas Block & Multi-Position Piston Regulator Plug", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Clean carbon from regulator ports (Normal/Suppressed/Adverse); verify detent clicks." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-PST-003", parent_part_code: Some("AR15P-UPR-PST-002"), subsystem: "Barrel & Piston System", display_name: "Piston Cup & Sealing Rings", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Run DRY — do not oil piston head or gas cylinder (prevents carbon fouling)." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-PST-004", parent_part_code: Some("AR15P-UPR-PST-002"), subsystem: "Barrel & Piston System", display_name: "Operating Rod & Return Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Roll-check op-rod on flat surface for straightness; verify spring tension." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-PST-005", parent_part_code: Some("AR15P-UPR-REC-001"), subsystem: "Barrel & Piston System", display_name: "Op-Rod Receiver Bushing", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Ensure tight press fit in upper receiver gas-tube hole." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-HGD-006", parent_part_code: Some("AR15P-UPR-REC-001"), subsystem: "Barrel & Piston System", display_name: "Piston-Clearance Handguard & Muzzle Device", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify tool-less top rail removal for piston service." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-BCG-001", parent_part_code: Some("AR15P-UPR-REC-001"), subsystem: "Bolt Carrier Group", display_name: "One-Piece Piston Bolt Carrier (w/ Integral Strike Key)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(20000), service_interval_days: None, armorer_spec_notes: "Inspect anti-tilt ski pads and strike anvil face for peening." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-BCG-002", parent_part_code: Some("AR15P-UPR-BCG-001"), subsystem: "Bolt Carrier Group", display_name: "Bolt Body, Spring-Loaded Bolt Ring & Extractor", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "No gas rings on piston bolt; inspect bolt center spring and extractor spring." },
    BlueprintNodeSeed { part_code: "AR15P-UPR-BCG-003", parent_part_code: Some("AR15P-UPR-BCG-001"), subsystem: "Bolt Carrier Group", display_name: "Cam Pin, Firing Pin & Retaining Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Check firing pin safety plunger (if equipped) and protrusion 0.028\"–0.036\"." },
    BlueprintNodeSeed { part_code: "AR15P-LWR-REC-001", parent_part_code: None, subsystem: "Lower Receiver & FCG", display_name: "Stripped Lower Receiver & Controls", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized receiver; check ambi controls and safety function." },
    BlueprintNodeSeed { part_code: "AR15P-LWR-FCG-002", parent_part_code: Some("AR15P-LWR-REC-001"), subsystem: "Lower Receiver & FCG", display_name: "Fire Control Group (Trigger/Hammer/Disconnector/Pins)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify positive reset and SAFE/SEMI engagement." },
    BlueprintNodeSeed { part_code: "AR15P-LWR-BUF-003", parent_part_code: Some("AR15P-LWR-REC-001"), subsystem: "Buffer & Stock System", display_name: "Anti-Tilt Buffer Tube, H2/H3 Buffer, Spring & Stock", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Inspect lower buffer tube lip for carrier-tilt wear; stake castle nut at 40 ft-lbs." },
];

const AR10_DI_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "AR10-UPR-REC-001", parent_part_code: None, subsystem: "Upper Receiver", display_name: "Large-Frame Upper Receiver (SR-25 / DPMS Pattern)", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify pattern compatibility (SR-25/DPMS High vs Low rail height)." },
    BlueprintNodeSeed { part_code: "AR10-UPR-CHG-002", parent_part_code: Some("AR10-UPR-REC-001"), subsystem: "Upper Receiver", display_name: "AR-10 Charging Handle & Ejection Port Cover", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(8000), service_interval_days: None, armorer_spec_notes: "Check heavy spring latch and shaft alignment." },
    BlueprintNodeSeed { part_code: "AR10-UPR-BBL-001", parent_part_code: Some("AR10-UPR-REC-001"), subsystem: "Barrel & Gas System", display_name: "Heavy Precision Barrel (.308 / 6.5 CM) & Barrel Nut", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(8000), service_interval_days: None, armorer_spec_notes: "Check 7.62 NATO / 6.5 CM headspace GO/NO-GO. Monitor throat erosion on 6.5 CM past 2,500 rds." },
    BlueprintNodeSeed { part_code: "AR10-UPR-GAS-002", parent_part_code: Some("AR10-UPR-BBL-001"), subsystem: "Barrel & Gas System", display_name: "Adjustable Gas Block & Rifle/+2 Gas Tube", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Record regulator click setting for suppressed vs unsuppressed duty ammo." },
    BlueprintNodeSeed { part_code: "AR10-UPR-HGD-003", parent_part_code: Some("AR10-UPR-REC-001"), subsystem: "Barrel & Gas System", display_name: "Free-Float Handguard & Muzzle Brake/Suppressor Mount", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify barrel concentricity with alignment rod before suppressed firing." },
    BlueprintNodeSeed { part_code: "AR10-UPR-BCG-001", parent_part_code: Some("AR10-UPR-REC-001"), subsystem: "Bolt Carrier Group", display_name: "Heavy Large-Frame Bolt Carrier & Staked Gas Key", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Inspect gas key staking and carrier rail wear." },
    BlueprintNodeSeed { part_code: "AR10-UPR-BCG-002", parent_part_code: Some("AR10-UPR-BCG-001"), subsystem: "Bolt Carrier Group", display_name: "High-Pressure Bolt Body, Dual Ejectors & Gas Rings", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(4000), service_interval_days: None, armorer_spec_notes: "Replace 3-pack gas rings at 4,000 rds; verify small firing-pin aperture (0.062\" for 6.5 CM)." },
    BlueprintNodeSeed { part_code: "AR10-UPR-BCG-003", parent_part_code: Some("AR10-UPR-BCG-002"), subsystem: "Bolt Carrier Group", display_name: "Extractor, Heavy Spring & Cam Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(4000), service_interval_days: None, armorer_spec_notes: "Inspect brass swipe marks and extractor claw integrity." },
    BlueprintNodeSeed { part_code: "AR10-UPR-BCG-004", parent_part_code: Some("AR10-UPR-BCG-001"), subsystem: "Bolt Carrier Group", display_name: "High-Pressure Firing Pin & Retaining Pin", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(8000), service_interval_days: None, armorer_spec_notes: "Check tip for primer piercing or cratering." },
    BlueprintNodeSeed { part_code: "AR10-LWR-REC-001", parent_part_code: None, subsystem: "Lower Receiver & FCG", display_name: "Large-Frame Lower Receiver (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized receiver. Verify SR-25 magazine lockup and bolt catch engagement." },
    BlueprintNodeSeed { part_code: "AR10-LWR-FCG-002", parent_part_code: Some("AR10-LWR-REC-001"), subsystem: "Lower Receiver & FCG", display_name: "Two-Stage Precision Trigger Group", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Measure 1st/2nd stage pull weight (typ. 4.5 lbs total); check safety & disconnector." },
    BlueprintNodeSeed { part_code: "AR10-LWR-BUF-003", parent_part_code: Some("AR10-LWR-REC-001"), subsystem: "Buffer & Stock System", display_name: "Extended AR-10 Buffer Tube, Heavy Buffer, Spring & Precision Stock", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(4000), service_interval_days: None, armorer_spec_notes: "CRITICAL: Verify correct AR-10 buffer length (2.5\" carbine or 3.25\" A5 tube) so carrier key never strikes lower!" },
    BlueprintNodeSeed { part_code: "AR10-OPT-PRI-001", parent_part_code: Some("AR10-UPR-REC-001"), subsystem: "Optics & Support", display_name: "Precision Variable Scope, Cantilever Mount & Bipod", criticality: "OPTIC_ACCESSORY", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Ring cap screws 18–20 in-lbs; base mount 45–65 in-lbs; witness-mark fasteners." },
];

const PISTOL_GLOCK_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "GLK-SLD-BDY-001", parent_part_code: None, subsystem: "Slide Assembly", display_name: "Stripped Slide", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify slide serial matches frame/barrel; inspect breech face for erosion." },
    BlueprintNodeSeed { part_code: "GLK-SLD-BBL-002", parent_part_code: Some("GLK-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Barrel", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Inspect polygonal/Marksman rifling, locking lugs, and feed ramp polish." },
    BlueprintNodeSeed { part_code: "GLK-SLD-RSA-003", parent_part_code: Some("GLK-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Recoil Spring Assembly (RSA)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Gen 3: replace every 3,000 rds. Gen 4/5 dual-spring RSA: replace every 5,000 rds. Perform recoil spring test!" },
    BlueprintNodeSeed { part_code: "GLK-SLD-STR-001", parent_part_code: Some("GLK-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Firing Pin (Striker)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Inspect striker tip and cruciform engagement lug. KEEP DRY — no oil in striker channel!" },
    BlueprintNodeSeed { part_code: "GLK-SLD-STR-002", parent_part_code: Some("GLK-SLD-STR-001"), subsystem: "Slide Assembly", display_name: "Firing Pin (Striker) Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Standard 5.5 lb OEM spring; replace if coils deform or light strikes occur." },
    BlueprintNodeSeed { part_code: "GLK-SLD-STR-003", parent_part_code: Some("GLK-SLD-STR-001"), subsystem: "Slide Assembly", display_name: "Spring Cups (Pair) & Spacer Sleeve", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Spring cup seam MUST be offset 90 degrees from striker spring coil end." },
    BlueprintNodeSeed { part_code: "GLK-SLD-STR-004", parent_part_code: Some("GLK-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Firing Pin Channel Liner", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "CRITICAL: KEEP DRY! Oil traps carbon & causes light primer strikes. Verify bevel faces muzzle." },
    BlueprintNodeSeed { part_code: "GLK-SLD-SAF-005", parent_part_code: Some("GLK-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Firing Pin Safety Plunger & Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify plunger physically blocks forward striker movement until depressed. Keep dry." },
    BlueprintNodeSeed { part_code: "GLK-SLD-EXT-006", parent_part_code: Some("GLK-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Extractor (Loaded Chamber Indicator)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect claw hook for chipping and verify clean LCI tactile protrusion." },
    BlueprintNodeSeed { part_code: "GLK-SLD-EXT-007", parent_part_code: Some("GLK-SLD-EXT-006"), subsystem: "Slide Assembly", display_name: "Extractor Depressor Plunger, Spring & Bearing", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Metal plunger faces extractor; polymer bearing faces slide cover plate. Keep dry." },
    BlueprintNodeSeed { part_code: "GLK-SLD-BKP-008", parent_part_code: Some("GLK-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Slide Cover Plate (Backplate)", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify crisp lock detent on spacer sleeve; inspect polymer rails for cracks." },
    BlueprintNodeSeed { part_code: "GLK-SLD-SGT-009", parent_part_code: Some("GLK-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Front Sight & Rear Sight (Tritium / Iron)", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Front sight hex screw w/ blue Loctite (10 in-lbs). Check tritium lamp brightness." },
    BlueprintNodeSeed { part_code: "GLK-SLD-MOS-010", parent_part_code: Some("GLK-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Optics Mounting Plate / MOS Screws", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "CRITICAL: Verify right-side optic screw does NOT impinge extractor depressor plunger channel! Torque 12–15 in-lbs." },
    BlueprintNodeSeed { part_code: "GLK-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & FCG", display_name: "Polymer Frame (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Inspect front/rear steel rail inserts for play or cracking." },
    BlueprintNodeSeed { part_code: "GLK-FRM-LCK-002", parent_part_code: Some("GLK-FRM-BDY-001"), subsystem: "Frame & FCG", display_name: "Locking Block & Locking Block Pin", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Inspect barrel camming ledge for peening or hairline fractures." },
    BlueprintNodeSeed { part_code: "GLK-FRM-TMH-003", parent_part_code: Some("GLK-FRM-BDY-001"), subsystem: "Frame & FCG", display_name: "Trigger Mechanism Housing w/ Ejector", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify drop safety shelf intact and ejector tip undamaged." },
    BlueprintNodeSeed { part_code: "GLK-FRM-TRG-004", parent_part_code: Some("GLK-FRM-TMH-003"), subsystem: "Frame & FCG", display_name: "Trigger Bar, Cruciform & Trigger Shoe (w/ Safety)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Use armorer half-backplate to confirm >= 2/3 cruciform-to-striker lug sear engagement! Verify trigger safety tab blocks rear travel." },
    BlueprintNodeSeed { part_code: "GLK-FRM-TRG-005", parent_part_code: Some("GLK-FRM-TMH-003"), subsystem: "Frame & FCG", display_name: "Trigger Connector", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify proper bend angle (slight gap off housing); single drop of oil at connector/trigger bar interface." },
    BlueprintNodeSeed { part_code: "GLK-FRM-TRG-006", parent_part_code: Some("GLK-FRM-TMH-003"), subsystem: "Frame & FCG", display_name: "Trigger Spring (Coil / Gen 5 Linear)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Gen 3/4: S-hook orientation verified. Replace at 5,000 rds preventively." },
    BlueprintNodeSeed { part_code: "GLK-FRM-CTL-007", parent_part_code: Some("GLK-FRM-BDY-001"), subsystem: "Frame & FCG", display_name: "Slide Stop Lever & Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Confirm crisp downward return spring tension and positive lock-back on empty mag." },
    BlueprintNodeSeed { part_code: "GLK-FRM-CTL-008", parent_part_code: Some("GLK-FRM-BDY-001"), subsystem: "Frame & FCG", display_name: "Slide Lock & Leaf/Coil Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Groove on slide lock MUST face rearward toward shooter! Spring sits fully flush in frame channel." },
    BlueprintNodeSeed { part_code: "GLK-FRM-CTL-009", parent_part_code: Some("GLK-FRM-BDY-001"), subsystem: "Frame & FCG", display_name: "Magazine Catch & Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Check polymer ledge wear against metal-lined mags; verify positive mag retention." },
    BlueprintNodeSeed { part_code: "GLK-FRM-PIN-010", parent_part_code: Some("GLK-FRM-BDY-001"), subsystem: "Frame & FCG", display_name: "Trigger Pin & Trigger Housing Pin", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Ensure slide stop lever engages center groove of trigger pin." },
    BlueprintNodeSeed { part_code: "GLK-FRM-GRP-011", parent_part_code: Some("GLK-FRM-BDY-001"), subsystem: "Frame & FCG", display_name: "Modular Backstrap / Beavertail", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify long trigger housing pin installed when backstrap is fitted." },
];

const PISTOL_MODULAR_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "MOD-FCU-CHS-001", parent_part_code: None, subsystem: "Serialized FCU Chassis", display_name: "Fire Control Unit (FCU) Serialized Chassis", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized firearm! Can move independently across grip modules and slide assemblies." },
    BlueprintNodeSeed { part_code: "MOD-FCU-TRG-002", parent_part_code: Some("MOD-FCU-CHS-001"), subsystem: "Serialized FCU Chassis", display_name: "Trigger Shoe, Trigger Bar & Trigger Return Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect trigger return spring hook and safety lever engagement." },
    BlueprintNodeSeed { part_code: "MOD-FCU-SER-003", parent_part_code: Some("MOD-FCU-CHS-001"), subsystem: "Serialized FCU Chassis", display_name: "Sear, Sear Housing & Dual Sear Springs", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify secondary sear notch integrity and smooth pivot; confirm voluntary upgrade compliance (P320)." },
    BlueprintNodeSeed { part_code: "MOD-FCU-CTL-004", parent_part_code: Some("MOD-FCU-CHS-001"), subsystem: "Serialized FCU Chassis", display_name: "Takedown Lever, Safety Lever & Slide Catch", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check takedown safety lever and optional manual thumb safety / mag disconnect." },
    BlueprintNodeSeed { part_code: "MOD-GRP-MOD-001", parent_part_code: None, subsystem: "Grip Module", display_name: "Interchangeable Grip Module (S/M/L / Carry / Full)", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Non-serialized chassis housing. Record grip size and magwell compatibility." },
    BlueprintNodeSeed { part_code: "MOD-GRP-MAG-002", parent_part_code: Some("MOD-GRP-MOD-001"), subsystem: "Grip Module", display_name: "Magazine Catch, Wedge & Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify reversible mag release wedge locks cleanly." },
    BlueprintNodeSeed { part_code: "MOD-SLD-BDY-001", parent_part_code: None, subsystem: "Slide Assembly", display_name: "Slide (Optic-Ready) & Cover Plate", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Inspect breech face, optic footprint screws (15–18 in-lbs), and front/rear sights." },
    BlueprintNodeSeed { part_code: "MOD-SLD-BBL-002", parent_part_code: Some("MOD-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Barrel", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Inspect chamber, hood lockup, and crown." },
    BlueprintNodeSeed { part_code: "MOD-SLD-RSA-003", parent_part_code: Some("MOD-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Recoil Spring & Guide Rod Assembly", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Orient flat sides of guide rod vertically on P320; replace at 5,000 rds." },
    BlueprintNodeSeed { part_code: "MOD-SLD-STR-004", parent_part_code: Some("MOD-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Striker Assembly & Striker Safety Lock", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Keep striker channel dry; verify striker safety lock blocks forward tip travel." },
    BlueprintNodeSeed { part_code: "MOD-SLD-EXT-005", parent_part_code: Some("MOD-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Extractor, Plunger & Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect claw and clean extractor pocket every 2,500 rds." },
];

const PISTOL_HAMMER_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "HMR-SLD-BDY-001", parent_part_code: None, subsystem: "Slide Assembly", display_name: "Slide & Front/Rear Sights", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Inspect locking lug recesses and slide rails for cracking." },
    BlueprintNodeSeed { part_code: "HMR-SLD-BBL-002", parent_part_code: Some("HMR-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Barrel, Locking Block / Bushing & Link/Pin", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(20000), service_interval_days: None, armorer_spec_notes: "Beretta 92: replace locking block at 15k–20k rds. 1911: check barrel link hole elongation & bushing fit." },
    BlueprintNodeSeed { part_code: "HMR-SLD-RSA-003", parent_part_code: Some("HMR-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Recoil Spring & Guide Rod", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(3000), service_interval_days: None, armorer_spec_notes: "1911 5\" standard 16 lb; replace every 3,000–5,000 rds to prevent frame battering." },
    BlueprintNodeSeed { part_code: "HMR-SLD-FPN-004", parent_part_code: Some("HMR-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Firing Pin, Firing Pin Spring & Block Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Verify firing pin block engages positively until trigger is fully rearward." },
    BlueprintNodeSeed { part_code: "HMR-SLD-EXT-005", parent_part_code: Some("HMR-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Extractor & Extractor Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "1911 internal extractor: verify 25–28 oz tension with gauge." },
    BlueprintNodeSeed { part_code: "HMR-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & Fire Control", display_name: "Metal Frame & Ejector (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Inspect frame rails and feed ramp." },
    BlueprintNodeSeed { part_code: "HMR-FRM-HMR-002", parent_part_code: Some("HMR-FRM-BDY-001"), subsystem: "Frame & Fire Control", display_name: "Hammer, Strut & Mainspring (Hammer Spring)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify half-cock intercept notch and full-cock hook sharpness." },
    BlueprintNodeSeed { part_code: "HMR-FRM-SER-003", parent_part_code: Some("HMR-FRM-BDY-001"), subsystem: "Frame & Fire Control", display_name: "Sear, Sear Spring & Disconnector", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check SA/DA pull weight and verify hammer cannot follow slide home." },
    BlueprintNodeSeed { part_code: "HMR-FRM-TRG-004", parent_part_code: Some("HMR-FRM-BDY-001"), subsystem: "Frame & Fire Control", display_name: "Trigger, Trigger Bow / Draw Bar & Return Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check trigger reset spring (P226/Beretta TRS is a known 5k-rd wear item)." },
    BlueprintNodeSeed { part_code: "HMR-FRM-SAF-005", parent_part_code: Some("HMR-FRM-BDY-001"), subsystem: "Frame & Fire Control", display_name: "Manual Safety / Decocker & Grip Safety (1911)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Test decocker safety drop and thumb/grip safety positive block." },
    BlueprintNodeSeed { part_code: "HMR-FRM-GRP-006", parent_part_code: Some("HMR-FRM-BDY-001"), subsystem: "Frame & Fire Control", display_name: "Grip Panels, Bushings & Screws", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify screws clear magazine body; O-ring under screw heads." },
];

const REVOLVER_DA_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "REV-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & Barrel", display_name: "Frame & Sideplate w/ Screws (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Inspect top strap for flame-cutting; never pry sideplate." },
    BlueprintNodeSeed { part_code: "REV-FRM-BBL-002", parent_part_code: Some("REV-FRM-BDY-001"), subsystem: "Frame & Barrel", display_name: "Barrel, Shroud & Front/Rear Sights", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Check forcing cone for cracks/erosion and barrel-cylinder gap (0.004\"–0.008\" feeler gauge)." },
    BlueprintNodeSeed { part_code: "REV-CYL-BDY-001", parent_part_code: Some("REV-FRM-BDY-001"), subsystem: "Cylinder & Crane", display_name: "Cylinder (Serialized/Fitted)", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Check endshake (<= 0.002\"), rotational lockup, and chamber alignment with range rod." },
    BlueprintNodeSeed { part_code: "REV-CYL-CRN-002", parent_part_code: Some("REV-CYL-BDY-001"), subsystem: "Cylinder & Crane", display_name: "Crane / Yoke, Extractor Rod, Star & Center Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect crane alignment (never flick cylinder shut); keep area under extractor star spotless." },
    BlueprintNodeSeed { part_code: "REV-CYL-STP-003", parent_part_code: Some("REV-FRM-BDY-001"), subsystem: "Cylinder & Crane", display_name: "Cylinder Stop, Spring & Hand (Pawl)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify carry-up timing on every chamber in both slow DA and SA." },
    BlueprintNodeSeed { part_code: "REV-FCG-HMR-001", parent_part_code: Some("REV-FRM-BDY-001"), subsystem: "Lockwork & FCG", display_name: "Hammer, Mainspring & Strain Screw", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Strain screw MUST be fully seated for reliable primer ignition." },
    BlueprintNodeSeed { part_code: "REV-FCG-TRG-002", parent_part_code: Some("REV-FRM-BDY-001"), subsystem: "Lockwork & FCG", display_name: "Trigger & Rebound Slide / Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Confirm crisp trigger return and SA push-off safety test." },
    BlueprintNodeSeed { part_code: "REV-FCG-FPN-003", parent_part_code: Some("REV-FRM-BDY-001"), subsystem: "Lockwork & FCG", display_name: "Firing Pin & Transfer Bar / Hammer Block Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify transfer bar/hammer block prevents discharge unless trigger is fully pulled." },
    BlueprintNodeSeed { part_code: "REV-FRM-GRP-004", parent_part_code: Some("REV-FRM-BDY-001"), subsystem: "Frame & Barrel", display_name: "Grips & Escutcheon Hardware", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Confirm tight fit without shifting during heavy magnum recoil." },
];

const SHOTGUN_PUMP_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "R870-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Receiver (Steel/Alloy Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized receiver. Inspect ejection port and shell latch stakes." },
    BlueprintNodeSeed { part_code: "R870-RCV-BBL-002", parent_part_code: Some("R870-RCV-BDY-001"), subsystem: "Receiver & Barrel", display_name: "Barrel, Locking Recess & Choke Tube", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Anti-seize choke threads annually; verify barrel nut tightness before firing." },
    BlueprintNodeSeed { part_code: "R870-MAG-TUB-001", parent_part_code: Some("R870-RCV-BDY-001"), subsystem: "Magazine & Feeding", display_name: "Magazine Tube, Spring, High-Vis Follower & Cap/Extension", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: Some(365), armorer_spec_notes: "Replace mag spring when free length drops < 2x tube length; inspect for rust." },
    BlueprintNodeSeed { part_code: "R870-ACT-BAR-002", parent_part_code: Some("R870-RCV-BDY-001"), subsystem: "Action Group", display_name: "Forend & Dual Action Bars (Action Bar Sleeve)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Check dual bar braze/weld joints and forend nut tightness." },
    BlueprintNodeSeed { part_code: "R870-ACT-BLT-003", parent_part_code: Some("R870-ACT-BAR-002"), subsystem: "Action Group", display_name: "Bolt Body, Slide Assembly & Locking Block", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(20000), service_interval_days: None, armorer_spec_notes: "Confirm full vertical engagement of locking block into barrel extension." },
    BlueprintNodeSeed { part_code: "R870-ACT-FPN-004", parent_part_code: Some("R870-ACT-BLT-003"), subsystem: "Action Group", display_name: "Firing Pin & Retractor Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify firing pin retracts flush behind bolt face." },
    BlueprintNodeSeed { part_code: "R870-ACT-EXT-005", parent_part_code: Some("R870-ACT-BLT-003"), subsystem: "Action Group", display_name: "Extractor, Plunger & Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Upgrade MIM extractors to machined non-MIM Police extractor for LE duty." },
    BlueprintNodeSeed { part_code: "R870-RCV-EJC-006", parent_part_code: Some("R870-RCV-BDY-001"), subsystem: "Receiver & Barrel", display_name: "Ejector & Ejector Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Inspect ejector rivet/screw security and spring tip." },
    BlueprintNodeSeed { part_code: "R870-RCV-LTC-007", parent_part_code: Some("R870-RCV-BDY-001"), subsystem: "Magazine & Feeding", display_name: "Left & Right Shell Latches / Cartridge Stop & Interrupter", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify crisp single-shell release on stroke; prevent double-feed jams." },
    BlueprintNodeSeed { part_code: "R870-TRG-HSG-001", parent_part_code: Some("R870-RCV-BDY-001"), subsystem: "Trigger Plate Assembly", display_name: "Trigger Plate Housing (Trigger/Hammer/Sear/Safety/Carrier/Action Lock)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify carrier dog follower spring (upgrade to heavy Police spring), crossbolt/tang safety, and action bar release." },
    BlueprintNodeSeed { part_code: "R870-STK-BDY-001", parent_part_code: Some("R870-RCV-BDY-001"), subsystem: "Stock & Sights", display_name: "Buttstock, Stock Bolt & Recoil Pad", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Check stock bolt tightness annually." },
    BlueprintNodeSeed { part_code: "R870-OPT-SGT-002", parent_part_code: Some("R870-RCV-BDY-001"), subsystem: "Stock & Sights", display_name: "Ghost Ring / Bead Sights, Side Saddle & Sling Mounts", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Check receiver-mounted saddle bolts do NOT pinch receiver walls and bind action bars!" },
];

const SHOTGUN_SEMI_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "SGSA-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Receiver (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized receiver. Inspect bolt carrier guide tracks." },
    BlueprintNodeSeed { part_code: "SGSA-RCV-BBL-002", parent_part_code: Some("SGSA-RCV-BDY-001"), subsystem: "Receiver & Barrel", display_name: "Barrel & Choke Tube", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Inspect gas ports for plastic wad fouling; anti-seize choke tube." },
    BlueprintNodeSeed { part_code: "SGSA-GAS-SYS-001", parent_part_code: Some("SGSA-RCV-BBL-002"), subsystem: "Gas / Inertia System", display_name: "Gas Pistons (Dual ARGO / Blink) / Gas Cylinder & O-Rings", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(3000), service_interval_days: None, armorer_spec_notes: "Run pistons dry/minimal oil; scrape carbon build-up and inspect seals/O-rings every 1,000–3,000 rds." },
    BlueprintNodeSeed { part_code: "SGSA-ACT-BCG-001", parent_part_code: Some("SGSA-RCV-BDY-001"), subsystem: "Bolt & Recoil Group", display_name: "Bolt Carrier, Rotating Bolt Head & Cam Pin", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify smooth bolt head rotation and clean locking lug engagement." },
    BlueprintNodeSeed { part_code: "SGSA-ACT-FPN-002", parent_part_code: Some("SGSA-ACT-BCG-001"), subsystem: "Bolt & Recoil Group", display_name: "Firing Pin, Spring, Extractor, Ejector & Operating Handle", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(8000), service_interval_days: None, armorer_spec_notes: "Verify charging handle detent retention and extractor tension." },
    BlueprintNodeSeed { part_code: "SGSA-ACT-RCL-003", parent_part_code: Some("SGSA-RCV-BDY-001"), subsystem: "Bolt & Recoil Group", display_name: "Recoil Tube, Plunger & Return Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Clean recoil tube interior of debris/moisture; verify full bolt battery lockup." },
    BlueprintNodeSeed { part_code: "SGSA-MAG-TUB-001", parent_part_code: Some("SGSA-RCV-BDY-001"), subsystem: "Magazine & Trigger", display_name: "Magazine Tube, Spring & Follower", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: Some(365), armorer_spec_notes: "Inspect spring tension for reliable feeding of duty buckshot/slugs." },
    BlueprintNodeSeed { part_code: "SGSA-TRG-GRP-002", parent_part_code: Some("SGSA-RCV-BDY-001"), subsystem: "Magazine & Trigger", display_name: "Trigger Group, Shell Lifter & Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify shell drop lever, lifter timing, and crossbolt safety." },
    BlueprintNodeSeed { part_code: "SGSA-STK-EXT-001", parent_part_code: Some("SGSA-RCV-BDY-001"), subsystem: "Stock & Optics", display_name: "Handguard, Buttstock, Recoil Pad & Top Picatinny Rail", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Check top rail screws (15–18 in-lbs w/ blue Loctite) and ghost ring zero." },
];

const RIFLE_BOLT_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "BOLT-ACT-RCV-001", parent_part_code: None, subsystem: "Action & Barrel", display_name: "Receiver / Action & Recoil Lug (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized action. Inspect lug abutments for uniform contact and galling." },
    BlueprintNodeSeed { part_code: "BOLT-ACT-BBL-002", parent_part_code: Some("BOLT-ACT-RCV-001"), subsystem: "Action & Barrel", display_name: "Precision Barrel & Muzzle Brake / Thread Protector", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(3500), service_interval_days: None, armorer_spec_notes: "Track round count closely for precision accuracy life (6.5 CM ~2,500–3,000 rds; .308 Win ~5,000–8,000 rds). Verify headspace." },
    BlueprintNodeSeed { part_code: "BOLT-BLT-BDY-001", parent_part_code: Some("BOLT-ACT-RCV-001"), subsystem: "Bolt Assembly", display_name: "Bolt Body, Locking Lugs & Bolt Handle", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Light grease on rear of locking lugs and primary extraction cam." },
    BlueprintNodeSeed { part_code: "BOLT-BLT-FPN-002", parent_part_code: Some("BOLT-BLT-BDY-001"), subsystem: "Bolt Assembly", display_name: "Bolt Shroud, Cocking Piece, Firing Pin & Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Check firing pin protrusion (0.055\"–0.062\" on Rem 700) and keep firing pin assembly lightly oiled/clean." },
    BlueprintNodeSeed { part_code: "BOLT-BLT-EXT-003", parent_part_code: Some("BOLT-BLT-BDY-001"), subsystem: "Bolt Assembly", display_name: "Extractor (Sako/M16/Riveted) & Ejector Plunger/Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Verify smooth plunger movement and clean carbon from bolt face recess." },
    BlueprintNodeSeed { part_code: "BOLT-TRG-ASM-001", parent_part_code: Some("BOLT-ACT-RCV-001"), subsystem: "Trigger & Chassis", display_name: "Precision Trigger Assembly & Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: Some(365), armorer_spec_notes: "CRITICAL: Log measured trigger pull weight (oz/lbs) and perform bolt-slam & bump safety drop checks!" },
    BlueprintNodeSeed { part_code: "BOLT-CHS-STK-002", parent_part_code: Some("BOLT-ACT-RCV-001"), subsystem: "Trigger & Chassis", display_name: "Stock / Chassis, Bedding Block & Bottom Metal (DBM)", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify barrel free-float clearance with dollar-bill test all the way to recoil lug." },
    BlueprintNodeSeed { part_code: "BOLT-CHS-SCR-003", parent_part_code: Some("BOLT-CHS-STK-002"), subsystem: "Trigger & Chassis", display_name: "Front & Rear Action Screws", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(1000), service_interval_days: Some(180), armorer_spec_notes: "CRITICAL TORQUE SPEC: 65 in-lbs (aluminum chassis/pillars) or 45 in-lbs (wood/polymer). Check torque before every match/qualification!" },
    BlueprintNodeSeed { part_code: "BOLT-OPT-BAS-001", parent_part_code: Some("BOLT-ACT-RCV-001"), subsystem: "Optics & Accessories", display_name: "Scope Base / 20 MOA Rail & Scope Rings", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Base screws: 15–20 in-lbs w/ blue Loctite; ring caps 18–20 in-lbs; witness-mark all screws." },
    BlueprintNodeSeed { part_code: "BOLT-OPT-BPD-002", parent_part_code: Some("BOLT-CHS-STK-002"), subsystem: "Optics & Accessories", display_name: "Bipod Mount & Detachable Box Magazine (AICS)", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Inspect magazine feed lips for spread/damage." },
];

const RIFLE_RIMFIRE_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "RF22-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Receiver (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized receiver. Clean waxy .22 LR carbon buildup every 500–1,000 rds." },
    BlueprintNodeSeed { part_code: "RF22-RCV-BBL-002", parent_part_code: Some("RF22-RCV-BDY-001"), subsystem: "Receiver & Barrel", display_name: "Barrel & V-Block (2 Screws)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Torque V-block screws evenly (20–25 in-lbs); clean chamber carbon ring." },
    BlueprintNodeSeed { part_code: "RF22-ACT-BLT-001", parent_part_code: Some("RF22-RCV-BDY-001"), subsystem: "Bolt & Recoil", display_name: "Bolt Body, Firing Pin & Return Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "NEVER dry-fire without snap cap on rimfire; inspect firing pin stop pin and breech face." },
    BlueprintNodeSeed { part_code: "RF22-ACT-EXT-002", parent_part_code: Some("RF22-ACT-BLT-001"), subsystem: "Bolt & Recoil", display_name: "Extractor, Plunger & Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Upgrade to sharp tool-steel extractor for reliable .22 LR training extraction." },
    BlueprintNodeSeed { part_code: "RF22-ACT-CHG-003", parent_part_code: Some("RF22-RCV-BDY-001"), subsystem: "Bolt & Recoil", display_name: "Charging Handle, Guide Rod & Recoil Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify smooth travel without dragging in receiver slot." },
    BlueprintNodeSeed { part_code: "RF22-ACT-BUF-004", parent_part_code: Some("RF22-RCV-BDY-001"), subsystem: "Bolt & Recoil", display_name: "Bolt Buffer Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Replace steel pin with polyurethane buffer to reduce receiver wear; inspect for splitting." },
    BlueprintNodeSeed { part_code: "RF22-TRG-HSG-001", parent_part_code: Some("RF22-RCV-BDY-001"), subsystem: "Trigger & Stock", display_name: "Trigger Housing Group (Trigger/Hammer/Sear/Safety/Mag Release)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Test crossbolt safety and auto-bolt release function." },
    BlueprintNodeSeed { part_code: "RF22-STK-BDY-002", parent_part_code: Some("RF22-RCV-BDY-001"), subsystem: "Trigger & Stock", display_name: "Stock, Takedown Screw, Rotary Magazine & Sights", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Torque action takedown screw to 20 in-lbs; keep rotary magazine lips clean." },
];

const RIFLE_LEVER_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "LVR-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Receiver (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized receiver. Check side loading gate tension." },
    BlueprintNodeSeed { part_code: "LVR-RCV-BBL-002", parent_part_code: Some("LVR-RCV-BDY-001"), subsystem: "Receiver & Barrel", display_name: "Barrel, Tubular Magazine, Spring & Follower", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect mag tube for dents and magazine spring rust." },
    BlueprintNodeSeed { part_code: "LVR-ACT-LEV-001", parent_part_code: Some("LVR-RCV-BDY-001"), subsystem: "Lever & Bolt Action", display_name: "Finger Lever, Link & Pivot Screw", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check lever plunger detent tension; ensure lever stays closed under recoil." },
    BlueprintNodeSeed { part_code: "LVR-ACT-BLT-002", parent_part_code: Some("LVR-ACT-LEV-001"), subsystem: "Lever & Bolt Action", display_name: "Bolt, Locking Bolt & Firing Pin (1-pc/2-pc)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify locking bolt engages fully before trigger can release hammer." },
    BlueprintNodeSeed { part_code: "LVR-ACT-EXT-003", parent_part_code: Some("LVR-ACT-BLT-002"), subsystem: "Lever & Bolt Action", display_name: "Extractor, Ejector & Cartridge Carrier / Lifter", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(8000), service_interval_days: None, armorer_spec_notes: "Check carrier timing to prevent 'Marlin Jam'." },
    BlueprintNodeSeed { part_code: "LVR-FCG-HMR-001", parent_part_code: Some("LVR-RCV-BDY-001"), subsystem: "Fire Control & Stock", display_name: "Hammer, Mainspring, Trigger & Transfer Bar/Crossbolt Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify half-cock notch and safety block." },
    BlueprintNodeSeed { part_code: "LVR-STK-BDY-002", parent_part_code: Some("LVR-RCV-BDY-001"), subsystem: "Fire Control & Stock", display_name: "Forend, Barrel Band, Buttstock, Recoil Pad & Sights", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Check tang screw and barrel band tightness." },
];

const PCC_SMG_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "PCC-RCV-UPR-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Upper Receiver (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized upper (MP5/MPX). Inspect trunnion welds and rail straightness." },
    BlueprintNodeSeed { part_code: "PCC-RCV-BBL-002", parent_part_code: Some("PCC-RCV-UPR-001"), subsystem: "Receiver & Barrel", display_name: "Barrel & Tri-Lug / Threaded Muzzle", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Verify tri-lug lockup concentricity if suppressed." },
    BlueprintNodeSeed { part_code: "PCC-ACT-BCG-001", parent_part_code: Some("PCC-RCV-UPR-001"), subsystem: "Operating System", display_name: "Bolt Carrier, Bolt Head, Locking Piece & Rollers (x2) / Piston", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "MP5 Roller-Delayed: Measure bolt gap with feeler gauge (0.25mm–0.45mm / 0.010\"–0.018\"). Install 80-deg locking piece for heavy suppressed subsonic!" },
    BlueprintNodeSeed { part_code: "PCC-ACT-EXT-002", parent_part_code: Some("PCC-ACT-BCG-001"), subsystem: "Operating System", display_name: "Extractor, Extractor Spring, Firing Pin & Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(3000), service_interval_days: None, armorer_spec_notes: "HK copper/rifle extractor spring is primary wear item; replace immediately after any FTE malfunction." },
    BlueprintNodeSeed { part_code: "PCC-ACT-RCL-003", parent_part_code: Some("PCC-RCV-UPR-001"), subsystem: "Operating System", display_name: "Recoil Spring Assembly & Buffer", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Inspect recoil rod straightness and H-buffer polymer condition." },
    BlueprintNodeSeed { part_code: "PCC-ACT-CHG-004", parent_part_code: Some("PCC-RCV-UPR-001"), subsystem: "Operating System", display_name: "Cocking Tube & Charging Handle", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify cocking handle support clearance and smooth HK slap lockup." },
    BlueprintNodeSeed { part_code: "PCC-TRG-PCK-001", parent_part_code: Some("PCC-RCV-UPR-001"), subsystem: "Trigger Pack & Furniture", display_name: "Trigger Pack / Lower Housing & Selector (SEF / Navy)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Function check SAFE/SEMI/BURST/AUTO; verify ejector lever spring tension." },
    BlueprintNodeSeed { part_code: "PCC-STK-EXT-002", parent_part_code: Some("PCC-RCV-UPR-001"), subsystem: "Trigger Pack & Furniture", display_name: "Handguard, Collapsible/Folding Stock & Sights/Optic Rail", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Inspect stock locking pins and diopter drum sight detents." },
];

const LAUNCHER_LL_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "LL40-RCV-FRM-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Receiver / Frame (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Inspect hinge pin boss and breech face alignment." },
    BlueprintNodeSeed { part_code: "LL40-RCV-BBL-002", parent_part_code: Some("LL40-RCV-FRM-001"), subsystem: "Receiver & Barrel", display_name: "40mm / 37mm Barrel (Rifled/Smooth), Latch & Hinge Pin", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(1000), service_interval_days: Some(365), armorer_spec_notes: "Clean plastic/foam residue from rifling; verify zero play on locked barrel latch." },
    BlueprintNodeSeed { part_code: "LL40-ACT-BRC-001", parent_part_code: Some("LL40-RCV-FRM-001"), subsystem: "Breech & Fire Control", display_name: "Breech Block, Firing Pin & Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(1000), service_interval_days: None, armorer_spec_notes: "Verify firing pin retracts fully and striker aligns centered on 40mm primer." },
    BlueprintNodeSeed { part_code: "LL40-TRG-DAO-002", parent_part_code: Some("LL40-RCV-FRM-001"), subsystem: "Breech & Fire Control", display_name: "Double-Action Trigger/Hammer Mechanism & Crossbolt Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(2000), service_interval_days: None, armorer_spec_notes: "Verify DAO pull smoothness and positive safety block." },
    BlueprintNodeSeed { part_code: "LL40-EXT-OPT-001", parent_part_code: Some("LL40-RCV-FRM-001"), subsystem: "Stock & Sighting", display_name: "Foregrip, Collapsible Stock & Quadrant/Red-Dot Sight", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Verify range-indexed zero (10–50 yd) for sponge baton loads; inspect sight battery." },
];

const CROSSBOW_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "XBOW-LMB-RSR-001", parent_part_code: None, subsystem: "Riser & Limbs", display_name: "Riser Assembly (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Inspect CNC riser mounting bolts and foot stirrup security." },
    BlueprintNodeSeed { part_code: "XBOW-LMB-LMB-002", parent_part_code: Some("XBOW-LMB-RSR-001"), subsystem: "Riser & Limbs", display_name: "Split / Quad Limbs (or Recurve Limbs)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(1000), service_interval_days: Some(180), armorer_spec_notes: "SAFETY CRITICAL: Run cotton-ball snag test over limb faces before use to detect fiberglass splinters/delamination!" },
    BlueprintNodeSeed { part_code: "XBOW-LMB-PKT-003", parent_part_code: Some("XBOW-LMB-RSR-001"), subsystem: "Riser & Limbs", display_name: "Limb Pockets, Limb Bolts & Foot Stirrup", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Inspect pocket seats for cracking and verify balanced limb bolt depth." },
    BlueprintNodeSeed { part_code: "XBOW-DRV-STR-001", parent_part_code: Some("XBOW-LMB-LMB-002"), subsystem: "Powerplant / Drive", display_name: "Main Bowstring & Center Serving", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(400), service_interval_days: Some(730), armorer_spec_notes: "Wax string every 15–25 shots (never wax serving on Ravin). Replace string/cables every 2 years or 400 shots!" },
    BlueprintNodeSeed { part_code: "XBOW-DRV-CBL-002", parent_part_code: Some("XBOW-LMB-LMB-002"), subsystem: "Powerplant / Drive", display_name: "Buss / Yoke Cables & Cable Slide", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(400), service_interval_days: Some(730), armorer_spec_notes: "Check serving separation and cam timing marks; replace paired with main string." },
    BlueprintNodeSeed { part_code: "XBOW-DRV-CAM-003", parent_part_code: Some("XBOW-LMB-LMB-002"), subsystem: "Powerplant / Drive", display_name: "Cams / Pulleys, Axles & E-Clips", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(1000), service_interval_days: Some(365), armorer_spec_notes: "Verify cam lean/timing sync and axle E-clip retention." },
    BlueprintNodeSeed { part_code: "XBOW-DRV-STP-004", parent_part_code: Some("XBOW-LMB-RSR-001"), subsystem: "Powerplant / Drive", display_name: "String Stops / Dampeners", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(500), service_interval_days: None, armorer_spec_notes: "Check rubber bumper wear and equal contact distance from string." },
    BlueprintNodeSeed { part_code: "XBOW-TRG-RAL-001", parent_part_code: Some("XBOW-LMB-RSR-001"), subsystem: "Flight Rail & Trigger", display_name: "Flight Rail / Barrel & Bolt Retention Spring", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(90), armorer_spec_notes: "Apply light rail lube every 10–15 shots (if rail-guided); check retention spring tension." },
    BlueprintNodeSeed { part_code: "XBOW-TRG-BOX-002", parent_part_code: Some("XBOW-TRG-RAL-001"), subsystem: "Flight Rail & Trigger", display_name: "Trigger Box, Anti-Dry-Fire (ADF) & Auto-Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(1000), service_interval_days: Some(365), armorer_spec_notes: "Verify ADF blocks trigger release without properly nocked bolt; confirm auto-engage safety." },
    BlueprintNodeSeed { part_code: "XBOW-ACC-CRK-001", parent_part_code: Some("XBOW-TRG-RAL-001"), subsystem: "Stock & Accessories", display_name: "Stock, Foregrip Finger Guards & Cocking/De-Cocking Crank", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(500), service_interval_days: Some(365), armorer_spec_notes: "Inspect crank strap/cord for fraying and verify ratchet pawl lock." },
    BlueprintNodeSeed { part_code: "XBOW-ACC-OPT-002", parent_part_code: Some("XBOW-TRG-RAL-001"), subsystem: "Stock & Accessories", display_name: "Speed-Calibrated Crossbow Scope, Rings & Quiver", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify FPS speed-ring calibration and illuminated reticle battery." },
];

const KNIFE_FIXED_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "KNF-FIX-BLD-001", parent_part_code: None, subsystem: "Blade & Tang", display_name: "Fixed Blade & Full/Hidden Tang (Steel Alloy & Coating)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Inspect edge for micro-chipping, tip integrity, and corrosion; log steel alloy & edge bevel (e.g. 20 deg)." },
    BlueprintNodeSeed { part_code: "KNF-FIX-GRD-002", parent_part_code: Some("KNF-FIX-BLD-001"), subsystem: "Blade & Tang", display_name: "Guard / Bolster & Pommel", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify zero rattle or separation at blade-guard junction." },
    BlueprintNodeSeed { part_code: "KNF-FIX-HDL-003", parent_part_code: Some("KNF-FIX-BLD-001"), subsystem: "Handle & Sheath", display_name: "Handle Scales (G10/Micarta) & Hardware/Rivets/Lanyard Tube", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Check scale screw tightness (blue Loctite) and moisture under removable scales." },
    BlueprintNodeSeed { part_code: "KNF-FIX-SHT-004", parent_part_code: None, subsystem: "Handle & Sheath", display_name: "Sheath (Kydex/Leather/MOLLE) & Belt Attachment", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Perform inverted shake retention test; check Tek-Lok/MOLLE clip hardware." },
];

const KNIFE_FOLDER_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "KNF-FLD-BLD-001", parent_part_code: None, subsystem: "Blade & Pivot", display_name: "Folding Blade & Thumb Stud / Opener", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Inspect edge geometry, blade centering, and corrosion spots." },
    BlueprintNodeSeed { part_code: "KNF-FLD-PVT-002", parent_part_code: Some("KNF-FLD-BLD-001"), subsystem: "Blade & Pivot", display_name: "Pivot Screw, Barrel & Washers/Bearings (Phosphor Bronze/Ceramic)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Adjust pivot for zero side-to-side blade play; apply light synthetic pivot oil." },
    BlueprintNodeSeed { part_code: "KNF-FLD-LCK-001", parent_part_code: Some("KNF-FLD-BLD-001"), subsystem: "Locking Mechanism", display_name: "Lock Bar / AXIS Crossbar / Compression Lock & Springs", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "SAFETY CRITICAL: Perform light spine-tap test to confirm positive lockup; inspect Omega springs on crossbar locks." },
    BlueprintNodeSeed { part_code: "KNF-FLD-DTN-002", parent_part_code: Some("KNF-FLD-LCK-001"), subsystem: "Locking Mechanism", display_name: "Lock Bar Insert & Detent Ball", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify positive closed blade retention (does not shake open accidentally)." },
    BlueprintNodeSeed { part_code: "KNF-FLD-HDL-001", parent_part_code: None, subsystem: "Handle & Clip", display_name: "Handle Scales, Steel Liners & Backspacer/Standoffs", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Check Torx body screws (T6/T8) for tightness." },
    BlueprintNodeSeed { part_code: "KNF-FLD-CLP-002", parent_part_code: Some("KNF-FLD-HDL-001"), subsystem: "Handle & Clip", display_name: "Pocket Clip & Screws", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Check clip retention tension and screw threadlocker." },
];

const OPTIC_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "OPT-HSG-BDY-001", parent_part_code: None, subsystem: "Optic Housing", display_name: "Housing / Tube & Nitrogen/Argon Purge Seal (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Inspect housing for impact dents and internal fogging/seal failure." },
    BlueprintNodeSeed { part_code: "OPT-LNS-GLS-002", parent_part_code: Some("OPT-HSG-BDY-001"), subsystem: "Optic Housing", display_name: "Objective & Ocular Lenses (Multi-Coated / Germanium)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Clean with compressed air & optical tissue only; inspect coatings for scratches." },
    BlueprintNodeSeed { part_code: "OPT-ELC-EMT-001", parent_part_code: Some("OPT-HSG-BDY-001"), subsystem: "Electronics & Power", display_name: "Illumination Emitter / Reticle / Thermal Core", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify all daylight & NVG brightness settings and emitter clarity." },
    BlueprintNodeSeed { part_code: "OPT-ELC-BAT-002", parent_part_code: Some("OPT-ELC-EMT-001"), subsystem: "Electronics & Power", display_name: "Battery (CR2032 / CR123A / AA) & Cap O-Ring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "MANDATORY ANNUAL SWAP: Replace battery every 365 days; inspect contacts for corrosion and lube cap O-ring." },
    BlueprintNodeSeed { part_code: "OPT-MNT-TUR-001", parent_part_code: Some("OPT-HSG-BDY-001"), subsystem: "Turrets & Mount", display_name: "Elevation & Windage Turrets / Zero-Stop & Caps", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify tactile click tracking and zero-stop lock screws." },
    BlueprintNodeSeed { part_code: "OPT-MNT-RNG-002", parent_part_code: Some("OPT-HSG-BDY-001"), subsystem: "Turrets & Mount", display_name: "Mount / Scope Rings, Cross-Bolts & Lens Covers/Killflash", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Torque rings 15–20 in-lbs, rail clamp 45–65 in-lbs; apply witness marks." },
];

const SUPPRESSOR_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "SUP-TUB-OUT-001", parent_part_code: None, subsystem: "NFA Regulated Body", display_name: "Serialized Outer Tube / Welded Core (NFA Item)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(10000), service_interval_days: Some(365), armorer_spec_notes: "NFA REGULATED: Verify ATF Form 10/5 serial match. Inspect welds and exterior for thermal discoloration/bulging." },
    BlueprintNodeSeed { part_code: "SUP-COR-BFL-002", parent_part_code: Some("SUP-TUB-OUT-001"), subsystem: "NFA Regulated Body", display_name: "Baffle Stack (Monocore / Welded / User-Serviceable)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(2000), service_interval_days: None, armorer_spec_notes: "Weigh suppressor to track carbon buildup; inspect blast baffle erosion and check for any baffle strike evidence." },
    BlueprintNodeSeed { part_code: "SUP-MNT-INT-001", parent_part_code: Some("SUP-TUB-OUT-001"), subsystem: "Mounting & Sealing", display_name: "Mounting Interface (QD Collar / Direct Thread / Booster Piston & Spring)", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(1000), service_interval_days: None, armorer_spec_notes: "Clean QD locking teeth; verify alignment rod concentricity on host barrel. Lube pistol booster piston w/ white lithium grease." },
    BlueprintNodeSeed { part_code: "SUP-END-CAP-002", parent_part_code: Some("SUP-TUB-OUT-001"), subsystem: "Mounting & Sealing", display_name: "Front End Cap & High-Temp O-Rings", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(2000), service_interval_days: None, armorer_spec_notes: "Verify end cap matches caliber bore diameter; inspect for end-cap strike." },
    BlueprintNodeSeed { part_code: "SUP-ACC-CVR-003", parent_part_code: Some("SUP-TUB-OUT-001"), subsystem: "Mounting & Sealing", display_name: "Thermal Suppressor Cover / Mirage Wrap", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Inspect Kevlar/Nomex core for charring or melted cinch straps." },
];

// --- Phase 2 Model/Platform-Specific BOM Blueprint Node Trees ---

const PISTOL_GLOCK_GEN5_MOS_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "GLK5-SLD-MOS-001", parent_part_code: None, subsystem: "Gen5 MOS Slide Assembly", display_name: "Gen5 MOS nDLC Slide w/ Front Serrations (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify breech face & MOS cut threads; check extractor channel clearance with optic screws." },
    BlueprintNodeSeed { part_code: "GLK5-SLD-BBL-002", parent_part_code: Some("GLK5-SLD-MOS-001"), subsystem: "Gen5 MOS Slide Assembly", display_name: "Glock Marksman Barrel (GMB)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Gen5 recessed crown & polygonal Marksman rifling; inspect locking lug wear." },
    BlueprintNodeSeed { part_code: "GLK5-SLD-RSA-003", parent_part_code: Some("GLK5-SLD-MOS-001"), subsystem: "Gen5 MOS Slide Assembly", display_name: "Gen5 Dual Recoil Spring Assembly (RSA)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Replace every 5,000 rds; confirm vertical return-to-battery spring test." },
    BlueprintNodeSeed { part_code: "GLK5-SLD-STR-004", parent_part_code: Some("GLK5-SLD-MOS-001"), subsystem: "Gen5 MOS Slide Assembly", display_name: "Gen5 Oval-Tip Striker, Spring, Cups & Dry Channel Liner", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "KEEP CHANNEL DRY! Verify Gen5 teardrop firing pin safety plunger operates freely." },
    BlueprintNodeSeed { part_code: "GLK5-SLD-EXT-005", parent_part_code: Some("GLK5-SLD-MOS-001"), subsystem: "Gen5 MOS Slide Assembly", display_name: "Extractor, EDP Assembly & MOS Adapter Plate/Screws", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: Some(180), armorer_spec_notes: "Torque MOS plate screws 13 in-lbs w/ Vibratite VC-3; verify right screw does not bind EDP." },
    BlueprintNodeSeed { part_code: "GLK5-FRM-BDY-001", parent_part_code: None, subsystem: "Gen5 Frame & FCG", display_name: "Gen5 Polymer Frame w/ Flared Magwell (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Single-pin locking block architecture; inspect steel rail inserts." },
    BlueprintNodeSeed { part_code: "GLK5-FRM-FCG-002", parent_part_code: Some("GLK5-FRM-BDY-001"), subsystem: "Gen5 Frame & FCG", display_name: "Gen5 Trigger Bar, Linear Trigger Spring Housing & Dot Connector", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Confirm >= 2/3 cruciform engagement via armorer half-backplate; linear compression spring inside TMH." },
    BlueprintNodeSeed { part_code: "GLK5-FRM-CTL-003", parent_part_code: Some("GLK5-FRM-BDY-001"), subsystem: "Gen5 Frame & FCG", display_name: "Ambidextrous Slide Stop Lever, Coil Slide Lock Spring & Mag Catch", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify ambi slide stop engages cleanly on both sides and coil slide lock spring is seated." },
];

const PISTOL_SIG_P365_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "P365-FCU-CHS-001", parent_part_code: None, subsystem: "Serialized P365 FCU", display_name: "P365 Serialized Fire Control Unit (FCU) Chassis", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized chassis. Interchangeable across Standard/XL/X-Macro grip modules." },
    BlueprintNodeSeed { part_code: "P365-FCU-TRG-002", parent_part_code: Some("P365-FCU-CHS-001"), subsystem: "Serialized P365 FCU", display_name: "Trigger, Trigger Bar & Trigger Return Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Inspect trigger return spring hook fatigue (replace preventively every 5,000 rds)." },
    BlueprintNodeSeed { part_code: "P365-FCU-SER-003", parent_part_code: Some("P365-FCU-CHS-001"), subsystem: "Serialized P365 FCU", display_name: "Sear, Sear Spring, Safety Lever & Takedown Lever", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify safety lever lifts striker safety lock cleanly before sear drops." },
    BlueprintNodeSeed { part_code: "P365-SLD-BDY-001", parent_part_code: None, subsystem: "Slide & Barrel", display_name: "P365 Optic-Ready Slide (RMSc Cut) & XRAY3 Sights", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Check optic screw torque (15 in-lbs) and XRAY3 tritium brightness." },
    BlueprintNodeSeed { part_code: "P365-SLD-BBL-002", parent_part_code: Some("P365-SLD-BDY-001"), subsystem: "Slide & Barrel", display_name: "Barrel & Captive Dual Recoil Spring Assembly", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(2500), service_interval_days: None, armorer_spec_notes: "Micro-compact RSA wears faster: replace RSA every 2,500–3,000 rds!" },
    BlueprintNodeSeed { part_code: "P365-SLD-STR-003", parent_part_code: Some("P365-SLD-BDY-001"), subsystem: "Slide & Barrel", display_name: "P365 Striker Assembly, Striker Lock & Extractor", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Inspect striker lug for drag marks; keep striker sleeve bone-dry." },
    BlueprintNodeSeed { part_code: "P365-GRP-MOD-001", parent_part_code: None, subsystem: "Grip Module", display_name: "Polymer / AXG Grip Module & Reversible Mag Catch", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Record module size (Standard/XL/Macro) and inspect FCU rear retention pin." },
];

const PISTOL_SW_MP2_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "MP2-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & Chassis", display_name: "Polymer Frame w/ Embedded Stainless Chassis (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Inspect 4 interchangeable Palmswell inserts & frame tool." },
    BlueprintNodeSeed { part_code: "MP2-FRM-SER-002", parent_part_code: Some("MP2-FRM-BDY-001"), subsystem: "Frame & Chassis", display_name: "Sear Housing Block w/ Sear Deactivation Lever & Ejector", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify takedown via sear deactivation lever (allows disassembly without pulling trigger)." },
    BlueprintNodeSeed { part_code: "MP2-FRM-TRG-003", parent_part_code: Some("MP2-FRM-BDY-001"), subsystem: "Frame & Chassis", display_name: "M2.0 Flat-Face Trigger, Trigger Bar & Return Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify trigger bar loop geometry and positive trigger safety tab." },
    BlueprintNodeSeed { part_code: "MP2-SLD-BDY-001", parent_part_code: None, subsystem: "Slide Assembly", display_name: "Armornite Slide (Optics-Ready C.O.R.E.) & Sights", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify C.O.R.E. plate torque (15 in-lbs) and striker block detent under rear sight." },
    BlueprintNodeSeed { part_code: "MP2-SLD-BBL-002", parent_part_code: Some("MP2-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Barrel & Captive Steel Recoil Spring Assembly", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Replace RSA every 5,000 rds; inspect 1:10 twist bore." },
    BlueprintNodeSeed { part_code: "MP2-SLD-STR-003", parent_part_code: Some("MP2-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Striker Assembly, Striker Block Plunger & External Extractor", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect striker block spring; keep striker channel dry." },
];

const PISTOL_WALTHER_PDP_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "PDP-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & PDT FCG", display_name: "Performance Duty Texture Polymer Frame (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Check ambi slide release lever clearance." },
    BlueprintNodeSeed { part_code: "PDP-FRM-PDT-002", parent_part_code: Some("PDP-FRM-BDY-001"), subsystem: "Frame & PDT FCG", display_name: "Performance Duty Trigger (PDT) Assembly & Fire Control Housing", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify crisp 5.0–5.5 lb break, short reset, and trigger blade safety." },
    BlueprintNodeSeed { part_code: "PDP-SLD-BDY-001", parent_part_code: None, subsystem: "Slide & Barrel", display_name: "SuperTerrain Serration Slide (2.0 Optic Cut) & Sights", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify PDP 2.0 recoil lugs on optic plate; torque plate screws 15 in-lbs." },
    BlueprintNodeSeed { part_code: "PDP-SLD-BBL-002", parent_part_code: Some("PDP-SLD-BDY-001"), subsystem: "Slide & Barrel", display_name: "Stepped-Chamber Barrel & Recoil Spring Assembly", criticality: "WEAR_ITEM", is_serialized: true, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Clean stepped chamber shoulder thoroughly to prevent carbon ring extraction issues." },
    BlueprintNodeSeed { part_code: "PDP-SLD-STR-003", parent_part_code: Some("PDP-SLD-BDY-001"), subsystem: "Slide & Barrel", display_name: "Pre-Cocked Striker, Firing Pin Block & Extractor", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect firing pin safety plunger and dry striker channel." },
];

const PISTOL_ECHELON_COG_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "ECH-COG-CHS-001", parent_part_code: None, subsystem: "Serialized COG Chassis", display_name: "Central Operating Group (COG) Serialized Stainless Chassis", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized self-contained FCU; transfers cleanly across S/M/L grip modules." },
    BlueprintNodeSeed { part_code: "ECH-COG-FCG-002", parent_part_code: Some("ECH-COG-CHS-001"), subsystem: "Serialized COG Chassis", display_name: "Dual-Sear Fire Control Group, Trigger & Ambi Controls", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify secondary drop-safety sear engagement and full ambi mag/slide release." },
    BlueprintNodeSeed { part_code: "ECH-SLD-VIS-001", parent_part_code: None, subsystem: "Slide & VIS Optics", display_name: "Melonite Slide w/ Variable Interface System (VIS) Optic Pins", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify self-locking VIS pin set matches installed red dot footprint (RMR/DPP/RMSc)." },
    BlueprintNodeSeed { part_code: "ECH-SLD-BBL-002", parent_part_code: Some("ECH-SLD-VIS-001"), subsystem: "Slide & VIS Optics", display_name: "Hammer-Forged Barrel, Captive RSA & Striker Assembly", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Replace RSA at 5,000 rds; verify dry striker channel." },
    BlueprintNodeSeed { part_code: "ECH-GRP-MOD-001", parent_part_code: None, subsystem: "Grip Module", display_name: "Adaptive Grip Module & Backstrap", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Non-serialized grip housing; inspect takedown lever retention." },
];

const PISTOL_CZ_P10_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "P10-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & Trigger", display_name: "Fiberglass-Reinforced Polymer Frame (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Check steel locking block & rear rail pin security." },
    BlueprintNodeSeed { part_code: "P10-FRM-TRG-002", parent_part_code: Some("P10-FRM-BDY-001"), subsystem: "Frame & Trigger", display_name: "Trigger Bar, Trigger Safety, Disconnector & Sear Housing", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check crisp 4.5–5.0 lb break and positive trigger blade safety." },
    BlueprintNodeSeed { part_code: "P10-SLD-BDY-001", parent_part_code: None, subsystem: "Slide Assembly", display_name: "Nitride Slide (OR), Cold Hammer-Forged Barrel & RSA", criticality: "WEAR_ITEM", is_serialized: true, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Replace RSA at 5,000 rds; verify optic plate torque." },
    BlueprintNodeSeed { part_code: "P10-SLD-STR-002", parent_part_code: Some("P10-SLD-BDY-001"), subsystem: "Slide Assembly", display_name: "Striker, Rotating Striker Block & Heavy Extractor", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify rotating striker block rotates only on full trigger pull; keep channel dry." },
];

const PISTOL_FN_509_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "FN509-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & FCG", display_name: "Polymer Frame w/ Replaceable Steel Rails (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Support frame properly when driving tight locking block pin!" },
    BlueprintNodeSeed { part_code: "FN509-FRM-FCG-002", parent_part_code: Some("FN509-FRM-BDY-001"), subsystem: "Frame & FCG", display_name: "Hinged/Flat Duty Trigger, Sear & Ambi Slide/Mag Controls", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check sear drop safety and smooth trigger reset." },
    BlueprintNodeSeed { part_code: "FN509-SLD-BDY-001", parent_part_code: None, subsystem: "Slide & Optics", display_name: "Slide w/ Low-Profile Optics Mounting System & Suppressor Sights", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Check optic insert plate & O-ring; verify tritium iron co-witness." },
    BlueprintNodeSeed { part_code: "FN509-SLD-BBL-002", parent_part_code: Some("FN509-SLD-BDY-001"), subsystem: "Slide & Optics", display_name: "CHF Barrel (Standard/Threaded 1/2x28) & Recoil Spring Assembly", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Select standard vs yellow low-power RSA for suppressed vs duty +P loads." },
    BlueprintNodeSeed { part_code: "FN509-SLD-STR-003", parent_part_code: Some("FN509-SLD-BDY-001"), subsystem: "Slide & Optics", display_name: "Conical Striker, Striker Safety & External Extractor", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify updated conical striker tip (resistant to dry-fire fatigue)." },
];

const PISTOL_1911_GOV_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "1911-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & Lockwork", display_name: "Forged Steel/Alloy Frame & Ejector (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Inspect barrel bed impact surface and VIS (vertical impact surface)." },
    BlueprintNodeSeed { part_code: "1911-FRM-FCG-002", parent_part_code: Some("1911-FRM-BDY-001"), subsystem: "Frame & Lockwork", display_name: "Hammer, Sear, Disconnector & 3-Leaf Sear Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Perform hammer-follow test and measure SA trigger pull (4.0–5.0 lbs duty)." },
    BlueprintNodeSeed { part_code: "1911-FRM-SAF-003", parent_part_code: Some("1911-FRM-BDY-001"), subsystem: "Frame & Lockwork", display_name: "Thumb Safety, Beavertail Grip Safety & Mainspring Housing", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Confirm thumb safety positively blocks sear and grip safety blocks trigger bow." },
    BlueprintNodeSeed { part_code: "1911-SLD-BDY-001", parent_part_code: None, subsystem: "Slide & Barrel", display_name: "Forged Slide, Sights & Firing Pin Stop", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Inspect upper locking lug recesses for peening." },
    BlueprintNodeSeed { part_code: "1911-SLD-BBL-002", parent_part_code: Some("1911-SLD-BDY-001"), subsystem: "Slide & Barrel", display_name: "Barrel, Barrel Bushing, Swinging Link & Link Pin", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(20000), service_interval_days: None, armorer_spec_notes: "Inspect link hole elongation and confirm barrel rides on slide stop pin, not link, in battery." },
    BlueprintNodeSeed { part_code: "1911-SLD-RSA-003", parent_part_code: Some("1911-SLD-BDY-001"), subsystem: "Slide & Barrel", display_name: "Recoil Spring (16 lb .45 / 12 lb 9mm), Guide Rod & Plug", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(3000), service_interval_days: None, armorer_spec_notes: "Replace recoil spring every 2,500–3,000 rds to prevent frame battering!" },
    BlueprintNodeSeed { part_code: "1911-SLD-EXT-004", parent_part_code: Some("1911-SLD-BDY-001"), subsystem: "Slide & Barrel", display_name: "Internal Spring-Steel Extractor & Firing Pin/Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Verify 25–28 oz extractor tension with gauge; check Series 80 firing pin plunger if equipped." },
];

const PISTOL_2011_DS_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "2011-FRM-CHS-001", parent_part_code: None, subsystem: "Frame & Modular Grip", display_name: "Steel Sub-Frame Chassis (Serialized) & Polymer/Alloy Double-Stack Grip", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized upper steel frame; torque grip bushings/screws 15–18 in-lbs w/ blue Loctite." },
    BlueprintNodeSeed { part_code: "2011-FRM-FCG-002", parent_part_code: Some("2011-FRM-CHS-001"), subsystem: "Frame & Modular Grip", display_name: "Match Hammer, Sear, Disconnector, 3-Leaf Spring & Ambi Thumb Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify duty 4.0–4.5 lb SA pull, grip safety function, and zero hammer follow." },
    BlueprintNodeSeed { part_code: "2011-SLD-BDY-001", parent_part_code: None, subsystem: "Slide, Bull Barrel & DPO", display_name: "Optics-Ready Slide (DPO Plate) & Iron Sights", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify DPO optic plate torque (15 in-lbs) and witness marks." },
    BlueprintNodeSeed { part_code: "2011-SLD-BBL-002", parent_part_code: Some("2011-SLD-BDY-001"), subsystem: "Slide, Bull Barrel & DPO", display_name: "Match Bull Barrel (DLC/Stainless) & Swinging Link", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Bushingless bull barrel lockup; inspect lower lug feet & link pin fit." },
    BlueprintNodeSeed { part_code: "2011-SLD-RSA-003", parent_part_code: Some("2011-SLD-BDY-001"), subsystem: "Slide, Bull Barrel & DPO", display_name: "Dawson Tool-Less Guide Rod & Recoil Spring (11–13 lb)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(4000), service_interval_days: None, armorer_spec_notes: "Replace recoil spring every 4,000 rds; lube slide rails liberally." },
    BlueprintNodeSeed { part_code: "2011-SLD-EXT-004", parent_part_code: Some("2011-SLD-BDY-001"), subsystem: "Slide, Bull Barrel & DPO", display_name: "Tuned Extractor, Titanium Firing Pin & Extra-Power FP Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Series 70 drop-safety relies on titanium FP + XP spring — replace XP FP spring every 5,000 rds!" },
];

const PISTOL_BERETTA_92_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "B92-SLD-BDY-001", parent_part_code: None, subsystem: "Open-Top Slide & Barrel", display_name: "Open-Top Steel Slide w/ G-Decocker / FS Safety", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify firing pin plunger rises on trigger pull and decocker rotates safely." },
    BlueprintNodeSeed { part_code: "B92-SLD-LCK-002", parent_part_code: Some("B92-SLD-BDY-001"), subsystem: "Open-Top Slide & Barrel", display_name: "Barrel, Falling Locking Block (Gen 3) & Locking Plunger", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "CRITICAL WEAR ITEM: Inspect locking block wings for hairline cracks; replace preventively at 15,000–20,000 rds!" },
    BlueprintNodeSeed { part_code: "B92-SLD-RSA-003", parent_part_code: Some("B92-SLD-BDY-001"), subsystem: "Open-Top Slide & Barrel", display_name: "Recoil Spring (13 lb) & Guide Rod", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Replace recoil spring every 5,000 rds to extend locking block & frame life." },
    BlueprintNodeSeed { part_code: "B92-FRM-BDY-001", parent_part_code: None, subsystem: "Alloy Frame & DA/SA FCG", display_name: "7075 Aluminum Alloy Frame (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Inspect locking block recess and dust cover rail." },
    BlueprintNodeSeed { part_code: "B92-FRM-TRS-002", parent_part_code: Some("B92-FRM-BDY-001"), subsystem: "Alloy Frame & DA/SA FCG", display_name: "Trigger, Trigger Bar & Trigger Return Spring (TRS)", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Standard torsion TRS is a primary wear item; upgrade to Wolff TCU or replace every 5,000 rds." },
    BlueprintNodeSeed { part_code: "B92-FRM-HMR-003", parent_part_code: Some("B92-FRM-BDY-001"), subsystem: "Alloy Frame & DA/SA FCG", display_name: "Hammer, D-Hammer Spring, Sear & Firing Pin Block Lever", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify smooth DA (~8.5 lb w/ D-spring) and crisp SA (~4.0 lb)." },
];

const PISTOL_SIG_P226_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "P226-FRM-BDY-001", parent_part_code: None, subsystem: "Alloy Frame & DA/SA FCG", display_name: "Hard-Anodized Alloy Frame & Steel Locking Insert (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Apply grease (not thin oil) to frame slide rails!" },
    BlueprintNodeSeed { part_code: "P226-FRM-SRT-002", parent_part_code: Some("P226-FRM-BDY-001"), subsystem: "Alloy Frame & DA/SA FCG", display_name: "Short Reset Trigger (SRT) Sear, Safety Lever, Hammer & Mainspring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify decocking lever drops hammer safely onto intercept notch without striking firing pin." },
    BlueprintNodeSeed { part_code: "P226-FRM-TRS-003", parent_part_code: Some("P226-FRM-BDY-001"), subsystem: "Alloy Frame & DA/SA FCG", display_name: "Trigger Bar & Trigger Return Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Replace braided recoil spring & trigger return spring together every 5,000 rds." },
    BlueprintNodeSeed { part_code: "P226-SLD-BDY-001", parent_part_code: None, subsystem: "Stainless Slide & Barrel", display_name: "Stainless Nitron Slide, Barrel & Braided Recoil Spring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Check breech block roll pins (on older folded slides) or solid stainless extractor tension." },
    BlueprintNodeSeed { part_code: "P226-SLD-FPN-002", parent_part_code: Some("P226-SLD-BDY-001"), subsystem: "Stainless Slide & Barrel", display_name: "Firing Pin, Positioning Pin, Safety Lock & Extractor", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Inspect firing pin positioning pin for bending; replace every 5,000 rds." },
];

const PISTOL_CZ_75_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "CZ75-FRM-BDY-001", parent_part_code: None, subsystem: "Steel Frame & DA/SA FCG", display_name: "Steel Frame w/ Full-Length Internal Slide Rails (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Inspect full-length internal rail contact." },
    BlueprintNodeSeed { part_code: "CZ75-FRM-STP-002", parent_part_code: Some("CZ75-FRM-BDY-001"), subsystem: "Steel Frame & DA/SA FCG", display_name: "Slide Stop Cross-Pin", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "KNOWN WEAR ITEM: Slide stop pin absorbs barrel camming impact — inspect for cracking & keep spare!" },
    BlueprintNodeSeed { part_code: "CZ75-FRM-FCG-003", parent_part_code: Some("CZ75-FRM-BDY-001"), subsystem: "Steel Frame & DA/SA FCG", display_name: "Trigger, Trigger Return Spring, Sear Cage, Hammer & Safety/Decocker", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(8000), service_interval_days: None, armorer_spec_notes: "Inspect TRS torsion legs; Shadow 2 lacks firing pin block (verify extended FP spring)." },
    BlueprintNodeSeed { part_code: "CZ75-SLD-BDY-001", parent_part_code: None, subsystem: "Slide & Barrel", display_name: "Slide, Barrel, Recoil Spring & Firing Pin Retaining Roll Pin", criticality: "WEAR_ITEM", is_serialized: true, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Inspect firing pin retaining roll pin for dry-fire peening; use snap cap when dry firing!" },
];

const PISTOL_HK_VP9_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "VP9-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & Paddle Controls", display_name: "Ergonomic Polymer Frame w/ Modular Grip Panels & Paddle Mag Release (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized frame. Verify side grip panels & backstrap roll pin seated flush." },
    BlueprintNodeSeed { part_code: "VP9-FRM-TRG-002", parent_part_code: Some("VP9-FRM-BDY-001"), subsystem: "Frame & Paddle Controls", display_name: "Trigger Bar, Disconnector, Sear Catch & Return Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify crisp single-action-like break (~5.0 lbs) and positive trigger blade safety." },
    BlueprintNodeSeed { part_code: "VP9-SLD-BDY-001", parent_part_code: None, subsystem: "Slide & Striker", display_name: "Slide w/ Charging Supports (OR), Polygonal Barrel & Captive RSA", criticality: "WEAR_ITEM", is_serialized: true, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Replace RSA every 5,000 rds; inspect red cocking indicator visibility." },
    BlueprintNodeSeed { part_code: "VP9-SLD-STR-002", parent_part_code: Some("VP9-SLD-BDY-001"), subsystem: "Slide & Striker", display_name: "Striker Assembly, Drop Safety Catch & External Extractor", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify striker safety plunger blocks forward movement until trigger pulled." },
];

const PISTOL_RUGER_MK4_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "MK4-UPR-RCV-001", parent_part_code: None, subsystem: "Serialized Upper Receiver", display_name: "Tubular Upper Receiver & Bull/Target Barrel (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized UPPER receiver on Mark IV! Verify one-button rear takedown latch lockup." },
    BlueprintNodeSeed { part_code: "MK4-UPR-BLT-002", parent_part_code: Some("MK4-UPR-RCV-001"), subsystem: "Serialized Upper Receiver", display_name: "Cylindrical Bolt, Firing Pin, Extractor & Recoil Spring Assembly", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Clean waxy .22 LR residue from extractor claw and breech face every 1,000 rds." },
    BlueprintNodeSeed { part_code: "MK4-LWR-GRP-001", parent_part_code: None, subsystem: "Grip Frame & FCG", display_name: "Lower Grip Frame, Hammer, Sear, Ambi Safety & Mag Disconnect", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Test thumb safety and magazine disconnect safety function." },
];

const REVOLVER_SW_KLN_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "SWREV-FRM-BDY-001", parent_part_code: None, subsystem: "K/L/N Frame & Barrel", display_name: "Forged Frame, Sideplate & Pinned/Crushed Barrel (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Check B/C gap 0.004\"–0.008\" and forcing cone erosion on magnum loads." },
    BlueprintNodeSeed { part_code: "SWREV-CYL-ASM-002", parent_part_code: Some("SWREV-FRM-BDY-001"), subsystem: "Cylinder & Yoke", display_name: "Fluted Cylinder, Yoke, Extractor Rod & Center Pin", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify left-hand extractor rod thread tightness (blue Loctite); check endshake <= 0.002\"." },
    BlueprintNodeSeed { part_code: "SWREV-FCG-LCK-003", parent_part_code: Some("SWREV-FRM-BDY-001"), subsystem: "S&W Lockwork", display_name: "Hammer, Leaf Mainspring, Strain Screw, Rebound Slide & Hammer Block", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Confirm strain screw bottomed tight and hammer block rises smoothly on rebound slide." },
];

const REVOLVER_RUGER_GP100_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "GP100-FRM-BDY-001", parent_part_code: None, subsystem: "Solid Frame & Barrel", display_name: "Solid-Wall Investment Cast Frame & Full-Shroud Barrel (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "No sideplate — removable bottom trigger guard assembly! Check B/C gap & top strap." },
    BlueprintNodeSeed { part_code: "GP100-CYL-TRL-002", parent_part_code: Some("GP100-FRM-BDY-001"), subsystem: "Triple-Lock Cylinder", display_name: "Cylinder, Triple-Locking Crane (Front/Rear/Bottom) & Extractor Star", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Verify positive front crane latch engagement and chamber timing." },
    BlueprintNodeSeed { part_code: "GP100-TRG-GRP-003", parent_part_code: Some("GP100-FRM-BDY-001"), subsystem: "Removable Trigger Group", display_name: "Trigger Guard Sub-Assembly, Transfer Bar, Coil Mainspring & Pawl", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify transfer bar cleanly clears frame firing pin when trigger released." },
];

const REVOLVER_SA_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "SAREV-FRM-BDY-001", parent_part_code: None, subsystem: "Frame & Barrel", display_name: "Single-Action Frame, Loading Gate & Ejector Rod Housing (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Inspect ejector housing screw tightness and loading gate spring." },
    BlueprintNodeSeed { part_code: "SAREV-CYL-PIN-002", parent_part_code: Some("SAREV-FRM-BDY-001"), subsystem: "Cylinder & Base Pin", display_name: "Cylinder & Removable Base Pin / Latch", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Check cylinder bolt locking notches and base pin latch tension." },
    BlueprintNodeSeed { part_code: "SAREV-FCG-HMR-003", parent_part_code: Some("SAREV-FRM-BDY-001"), subsystem: "SA Lockwork", display_name: "Spur Hammer, Transfer Bar (or 4-Click Sear), Hand & Flat Mainspring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check half-cock loading notch (traditional) or transfer bar (New Model) safety." },
];

const RIFLE_SIG_MCX_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "MCX-UPR-REC-001", parent_part_code: None, subsystem: "Monolithic Upper & Piston", display_name: "MCX Upper Receiver w/ Quick-Change Barrel Clamp & Handguard", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Torque dual barrel clamp T27 Torx screws to 60 in-lbs evenly!" },
    BlueprintNodeSeed { part_code: "MCX-UPR-PST-002", parent_part_code: Some("MCX-UPR-REC-001"), subsystem: "Monolithic Upper & Piston", display_name: "Barrel, 2-Position Gas Valve, Piston & Operating Rod", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Run piston dry; verify (-) Normal vs (+) Adverse/Suppressed gas valve setting." },
    BlueprintNodeSeed { part_code: "MCX-UPR-BCG-003", parent_part_code: Some("MCX-UPR-REC-001"), subsystem: "Monolithic Upper & Piston", display_name: "Compact Carrier, Tapered-Lug Bolt & Dual Overhead Recoil Springs", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Bufferless self-contained dual recoil assembly; inspect firing pin latch safety." },
    BlueprintNodeSeed { part_code: "MCX-LWR-REC-001", parent_part_code: None, subsystem: "Lower & Folding Stock", display_name: "Ambi Lower Receiver (Serialized), Match Trigger & 1913 Folding Stock", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify rear 1913 stock hinge lockup and firing-pin-latch-compatible hammer profile." },
];

const RIFLE_FN_SCAR_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "SCAR-UPR-REC-001", parent_part_code: None, subsystem: "Monolithic Serialized Upper", display_name: "Extruded Aluminum Monolithic Upper Receiver (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized UPPER receiver! Torque 6 barrel cross-bolts to 62 in-lbs in sequence." },
    BlueprintNodeSeed { part_code: "SCAR-UPR-PST-002", parent_part_code: Some("SCAR-UPR-REC-001"), subsystem: "Monolithic Serialized Upper", display_name: "CHF Barrel, 2-Position Gas Regulator, Gas Piston & Gas Jet", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Clean piston dry; verify proper gas jet diameter when running high-backpressure suppressors!" },
    BlueprintNodeSeed { part_code: "SCAR-UPR-BCG-003", parent_part_code: Some("SCAR-UPR-REC-001"), subsystem: "Monolithic Serialized Upper", display_name: "Heavy Steel Bolt Carrier, NRCH Sled, Rotating Bolt & Recoil Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check rear polymer buffer plate for cracking; confirm optic is SCAR-17 recoil rated!" },
    BlueprintNodeSeed { part_code: "SCAR-LWR-MOD-001", parent_part_code: None, subsystem: "Lower & Folding Stock", display_name: "Polymer Trigger Module, FCG & Folding/Telescoping Stock Hinge", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect rear hinge plate screws (avoid aftermarket aluminum hinge plates that cant receiver screws)." },
];

const RIFLE_AK_PATTERN_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "AK-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Stamped/Milled Receiver, Front/Rear Trunnions & Rivets (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "ATF serialized receiver. Inspect front trunnion rivet tightness and center support rivet." },
    BlueprintNodeSeed { part_code: "AK-RCV-BBL-002", parent_part_code: Some("AK-RCV-BDY-001"), subsystem: "Receiver & Barrel", display_name: "Chrome-Lined Barrel, Gas Block, Gas Tube & Muzzle Brake w/ Detent", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(20000), service_interval_days: None, armorer_spec_notes: "Check 7.62x39 / 5.45x39 GO/NO-GO headspace and barrel pin security." },
    BlueprintNodeSeed { part_code: "AK-ACT-BCG-001", parent_part_code: Some("AK-RCV-BDY-001"), subsystem: "Long-Stroke Piston & Bolt", display_name: "Bolt Carrier w/ Riveted Long-Stroke Piston, Rotating Bolt & Firing Pin", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify free-floating firing pin rattles cleanly; inspect carrier tail peening." },
    BlueprintNodeSeed { part_code: "AK-ACT-RCL-002", parent_part_code: Some("AK-RCV-BDY-001"), subsystem: "Long-Stroke Piston & Bolt", display_name: "Telescoping Recoil Spring Assembly & Dust Cover", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Replace weakened recoil spring to prevent rear trunnion battering." },
    BlueprintNodeSeed { part_code: "AK-FCG-TRG-001", parent_part_code: Some("AK-RCV-BDY-001"), subsystem: "Fire Control & Furniture", display_name: "Hammer, Trigger, Disconnector, Retainer Plate & Lever Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Replace wire shepherd's hook with steel retainer plate; check safety dust-seal & SAFE block." },
];

const RIFLE_TAVOR_X95_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "X95-CHS-BDY-001", parent_part_code: None, subsystem: "Bullpup Chassis & Barrel", display_name: "Reinforced Polymer Bullpup Body & Serialized Steel Receiver Core", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Verify barrel lock wrench position and full-length Picatinny top rail alignment." },
    BlueprintNodeSeed { part_code: "X95-ACT-BCG-002", parent_part_code: Some("X95-CHS-BDY-001"), subsystem: "Long-Stroke Piston", display_name: "Long-Stroke Piston Carrier, Reversible Bolt, Recoil Guide & Gas Cylinder", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Headspace MUST be re-checked if swapping LH/RH bolt! Remove charging handle BEFORE pulling barrel." },
    BlueprintNodeSeed { part_code: "X95-FCG-PCK-003", parent_part_code: Some("X95-CHS-BDY-001"), subsystem: "Trigger Pack & Linkage", display_name: "Drop-In Trigger Pack, Transfer Linkage Rods & Ambi Safety", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Check linkage rod adjustment and trigger pack retaining pins." },
];

const RIFLE_M1A_M14_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "M1A-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Receiver, Barrel & Flash Suppressor w/ Castle Nut (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check 7.62 NATO headspace and castle nut set screw." },
    BlueprintNodeSeed { part_code: "M1A-GAS-CYL-002", parent_part_code: Some("M1A-RCV-BDY-001"), subsystem: "Gas System & Op-Rod", display_name: "Gas Cylinder, Piston, Spindle Valve & Gas Plug", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(2500), service_interval_days: None, armorer_spec_notes: "RUN GAS PISTON DRY! Perform tilt test after cleaning to confirm smooth piston slide." },
    BlueprintNodeSeed { part_code: "M1A-ACT-OPR-003", parent_part_code: Some("M1A-RCV-BDY-001"), subsystem: "Gas System & Op-Rod", display_name: "Operating Rod, Op-Rod Spring, Guide & Roller Bolt Assembly", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Apply grease (Lubriplate/Mobil 1) to bolt roller, camming tracks, and op-rod tab!" },
    BlueprintNodeSeed { part_code: "M1A-TRG-HSG-004", parent_part_code: Some("M1A-RCV-BDY-001"), subsystem: "Trigger Housing & Stock", display_name: "Trigger Group Housing, Safety & Stock Draw Pressure", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify firm 10–15 lb trigger guard lockup tension into stock." },
];

const RIFLE_M1_GARAND_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "M1G-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Forged Receiver, .30-06 Barrel & En-Bloc Clip Latch (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Use M2 Ball spec ammo (or vented gas plug) to prevent bending op-rod! Check throat/muzzle gauge." },
    BlueprintNodeSeed { part_code: "M1G-GAS-OPR-002", parent_part_code: Some("M1G-RCV-BDY-001"), subsystem: "Gas Cylinder & Op-Rod", display_name: "Gas Cylinder, Lock Screw, Operating Rod, Spring & Rotating Bolt", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Grease op-rod track and bolt lugs; check op-rod spring free length (19.5\"–20.25\")." },
    BlueprintNodeSeed { part_code: "M1G-TRG-HSG-003", parent_part_code: Some("M1G-RCV-BDY-001"), subsystem: "Trigger Housing & Stock", display_name: "Trigger Housing Group, Follower Arm/Rod & Walnut Stock", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Inspect trigger guard lockup lug wear and clip ejector spring tension." },
];

const RIFLE_MINI14_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "MN14-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Investment-Cast Steel Receiver & Tapered Barrel (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Torque 4 gas block screws evenly in crisscross pattern (35 in-lbs) with uniform side gaps!" },
    BlueprintNodeSeed { part_code: "MN14-ACT-SLD-002", parent_part_code: Some("MN14-RCV-BDY-001"), subsystem: "Slide & Rotating Bolt", display_name: "Operating Slide, Fixed Gas Pipe, Recoil Spring & Rotating Bolt", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(8000), service_interval_days: None, armorer_spec_notes: "Grease slide camway and bolt lugs; verify crisp extractor & bolt-face ejector." },
    BlueprintNodeSeed { part_code: "MN14-TRG-HSG-003", parent_part_code: Some("MN14-RCV-BDY-001"), subsystem: "Trigger Group & Stock", display_name: "Trigger Guard Assembly, Garand Safety & Folding/Synthetic Stock", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Correctional/perimeter rifle favorite: verify magazine latch tension and rear sight aperture." },
];

const RIFLE_TIKKA_T3X_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "T3X-ACT-RCV-001", parent_part_code: None, subsystem: "Action & Steel Recoil Lug", display_name: "T3x Flat-Top Receiver, Steel Recoil Lug & Free-Float Barrel (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(3500), service_interval_days: None, armorer_spec_notes: "Verify steel recoil lug seats flush in action slot before torquing action screws (45–55 in-lbs)." },
    BlueprintNodeSeed { part_code: "T3X-BLT-ASM-002", parent_part_code: Some("T3X-ACT-RCV-001"), subsystem: "70-Deg Two-Lug Bolt", display_name: "Teflon/Fluted Bolt Body, Metal Shroud, Sako Extractor & Firing Pin", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Inspect plunger ejector and cocking indicator red dot." },
    BlueprintNodeSeed { part_code: "T3X-TRG-CHS-003", parent_part_code: Some("T3X-ACT-RCV-001"), subsystem: "Trigger & Chassis", display_name: "Adjustable Single/Two-Stage Trigger, 2-Pos Safety & TAC A1 Chassis", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: Some(365), armorer_spec_notes: "Measure trigger pull (2–4 lbs); verify folding stock hinge and 20 MOA Picatinny rail torque." },
];

const RIFLE_SAVAGE_110_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "S110-ACT-RCV-001", parent_part_code: None, subsystem: "Action & Barrel Nut", display_name: "Model 110 Action, Barrel Nut & Heavy Threaded Barrel (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(3500), service_interval_days: None, armorer_spec_notes: "Headspace adjustable via barrel nut; verify GO/NO-GO headspace and barrel nut torque." },
    BlueprintNodeSeed { part_code: "S110-BLT-FLT-002", parent_part_code: Some("S110-ACT-RCV-001"), subsystem: "Floating Bolt Head", display_name: "Bolt Body, Floating Bolt Head, Cross-Pin, Extractor Ball & Ejector", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Check extractor detent ball & spring when servicing bolt face (tiny detent ball!)." },
    BlueprintNodeSeed { part_code: "S110-TRG-ACC-003", parent_part_code: Some("S110-ACT-RCV-001"), subsystem: "AccuTrigger & AccuStock", display_name: "AccuTrigger (w/ AccuRelease Safety Blade), 3-Pos Tang Safety & Bedding Rail", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: Some(365), armorer_spec_notes: "Confirm AccuRelease blade locks sear on bolt-slam if set too light; torque action screws 45–65 in-lbs." },
];

const RIFLE_MAUSER_98_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "M98-ACT-RCV-001", parent_part_code: None, subsystem: "Mauser 98 Action", display_name: "Forged Mauser 98 Receiver w/ Integral Recoil Lug & Barrel (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(8000), service_interval_days: None, armorer_spec_notes: "Inspect dual front lugs + rear 3rd safety lug recess and gas venting ports." },
    BlueprintNodeSeed { part_code: "M98-BLT-CRF-002", parent_part_code: Some("M98-ACT-RCV-001"), subsystem: "Controlled-Round Feed Bolt", display_name: "One-Piece Bolt, Full-Length Claw Extractor, Firing Pin & 3-Pos Shroud Safety", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify positive claw pickup from magazine and 3-position flag/Winchester safety blocking firing pin." },
    BlueprintNodeSeed { part_code: "M98-TRG-STK-003", parent_part_code: Some("M98-ACT-RCV-001"), subsystem: "Trigger & Floorplate", display_name: "Trigger Assembly, Hinged Floorplate & Bedded Stock (Guard Screws)", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Torque front & rear guard screws evenly to 45–55 in-lbs." },
];

const RIFLE_RIMFIRE_BOLT_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "RFB-ACT-RCV-001", parent_part_code: None, subsystem: "Rimfire Bolt Action", display_name: "Receiver, Free-Floating .22 LR / .17 HMR Barrel & Dovetail/Rail (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Clean lead/wax carbon ring at chamber throat every 500 rds; torque set screws (CZ 457: 45 in-lbs)." },
    BlueprintNodeSeed { part_code: "RFB-BLT-ASM-002", parent_part_code: Some("RFB-ACT-RCV-001"), subsystem: "Rimfire Bolt Group", display_name: "Bolt Body, Dual Claw Extractors, Rimfire Firing Pin & Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check dual extractor claws for rim debris; verify firing pin stop prevents chamber-edge peening." },
    BlueprintNodeSeed { part_code: "RFB-TRG-STK-003", parent_part_code: Some("RFB-ACT-RCV-001"), subsystem: "Trigger & Stock", display_name: "Adjustable Match Trigger, Safety, Action Screws & Detachable Mag", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: Some(365), armorer_spec_notes: "Torque stock action screws to 25–30 in-lbs; verify safety drop check." },
];

const RIFLE_MUZZLELOADER_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "MZL-ACT-FRM-001", parent_part_code: None, subsystem: "Break-Action Frame & Barrel", display_name: "Break-Action Frame, Hinge Pin & .50 Cal Nitride/Stainless Barrel (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Clean corrosive black powder/substitute fouling IMMEDIATELY after every range session!" },
    BlueprintNodeSeed { part_code: "MZL-BRC-PLG-002", parent_part_code: Some("MZL-ACT-FRM-001"), subsystem: "Breech Plug & Ignition", display_name: "Quick-Release Breech Plug (QRBP) & High-Temp Anti-Seize Threads", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(250), service_interval_days: Some(180), armorer_spec_notes: "CRITICAL: Inspect flash hole erosion (<= 0.035\") and grease breech plug threads so plug never seizes!" },
    BlueprintNodeSeed { part_code: "MZL-IGN-FPN-003", parent_part_code: Some("MZL-ACT-FRM-001"), subsystem: "Breech Plug & Ignition", display_name: "209 Primer Firing Pin, Bushing, Hammer, Trigger & Ramrod", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(500), service_interval_days: Some(365), armorer_spec_notes: "Shim firing pin bushing for zero blowback on 209 primers; inspect ramrod tips." },
];

const SHOTGUN_MOSSBERG_590_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "M590-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Heavy Barrel", display_name: "7075 Alloy Receiver w/ Top Tang Safety & Heavy-Walled Barrel (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: None, armorer_spec_notes: "Mil-Spec 590A1 thick-walled barrel & steel trigger guard; verify magazine cap lockup." },
    BlueprintNodeSeed { part_code: "M590-ACT-BAR-002", parent_part_code: Some("M590-RCV-BDY-001"), subsystem: "Action & Dual Extractors", display_name: "Forend Tube, Dual Action Bars, Bolt Slide & Dual Extractors", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Verify both left & right extractor claws move smoothly; inspect screwed-in ejector." },
    BlueprintNodeSeed { part_code: "M590-FED-STP-003", parent_part_code: Some("M590-RCV-BDY-001"), subsystem: "Feeding & Elevator", display_name: "Cartridge Stop, Cartridge Interrupter, Open Elevator & Mag Spring/Follower", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: Some(365), armorer_spec_notes: "Check cartridge stop/interrupter bend profile; replace magazine spring every 5,000 rds." },
    BlueprintNodeSeed { part_code: "M590-TRG-HSG-004", parent_part_code: Some("M590-RCV-BDY-001"), subsystem: "Trigger Group & Stock", display_name: "Metal Trigger Housing, Tang Safety Button/Block & Stock w/ Recoil Pad", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(15000), service_interval_days: None, armorer_spec_notes: "Upgrade polymer tang safety button to steel; verify positive safety block." },
];

const SHOTGUN_BERETTA_1301_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "B1301-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Steelium Barrel", display_name: "Alloy Receiver (Serialized), Steelium Barrel & Optima-HP Choke", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Verify Optima-HP choke tightness and top Picatinny rail screw torque (15 in-lbs)." },
    BlueprintNodeSeed { part_code: "B1301-GAS-BLK-002", parent_part_code: Some("B1301-RCV-BDY-001"), subsystem: "B-Link Gas System", display_name: "B-Link Self-Cleaning Gas Piston, Exhaust Valve & Cylinder Ring", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(3000), service_interval_days: None, armorer_spec_notes: "RUN B-LINK PISTON DRY! Scrape carbon from gas ports and ring grooves every 1,500–3,000 rds." },
    BlueprintNodeSeed { part_code: "B1301-ACT-BLT-003", parent_part_code: Some("B1301-RCV-BDY-001"), subsystem: "Rotating Bolt & Pro-Lifter", display_name: "Rotating Bolt Head, Carrier, Action Bars, Recoil Spring & Pro-Lifter", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify rotating bolt head cam pin wear and oversized bolt release shroud/tab." },
];

const SHOTGUN_INERTIA_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "SGIN-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Receiver (Serialized), Cryo Barrel & Choke Tube", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "No gas system! Inspect barrel extension locking abutments and rib alignment." },
    BlueprintNodeSeed { part_code: "SGIN-ACT-INR-002", parent_part_code: Some("SGIN-RCV-BDY-001"), subsystem: "Inertia Bolt Assembly", display_name: "Bolt Carrier, Heavy Inertia Spring, Rotating Bolt Head & Cam Pin", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check inertia spring compression inside carrier; keep bolt head rotation clean & lightly oiled." },
    BlueprintNodeSeed { part_code: "SGIN-STK-RCL-003", parent_part_code: Some("SGIN-RCV-BDY-001"), subsystem: "Recoil Tube & Trigger", display_name: "Stock Recoil Tube, Plunger, Return Spring & Trigger/Carrier Group", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: Some(365), armorer_spec_notes: "Clean moisture/debris from stock recoil tube annually to prevent sluggish bolt return!" },
];

const SHOTGUN_OVERUNDER_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "OU-RCV-BDY-001", parent_part_code: None, subsystem: "Action Frame & Hinge", display_name: "Boxlock Receiver, Hinge Pin/Trunnions & Top Locking Lever (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(50000), service_interval_days: None, armorer_spec_notes: "Grease hinge pin & locking bolt lightly; check top lever right-of-center reserve wear." },
    BlueprintNodeSeed { part_code: "OU-BBL-SET-002", parent_part_code: Some("OU-RCV-BDY-001"), subsystem: "Over/Under Barrel Set", display_name: "Upper/Lower Monobloc Barrels, Dual Ejectors & Choke Tubes (x2)", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: Some(25000), service_interval_days: Some(365), armorer_spec_notes: "Verify tight lockup on face (zero rattle w/ forend removed); clean & grease choke threads." },
    BlueprintNodeSeed { part_code: "OU-FCG-TRG-003", parent_part_code: Some("OU-RCV-BDY-001"), subsystem: "Selective Trigger & Furniture", display_name: "Inertia/Mechanical Single Selective Trigger, Dual Firing Pins, Forend & Stock", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(20000), service_interval_days: None, armorer_spec_notes: "Inspect lower firing pin tip (fires most rounds) for pitting; test O/U barrel selector." },
];

const PCC_SIG_MPX_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "MPX-UPR-REC-001", parent_part_code: None, subsystem: "Upper & Short-Stroke Piston", display_name: "Monolithic Upper Receiver, Quick-Change 9mm Barrel & Tappet Gas Valve", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Clean self-regulating tappet piston & gas plug dry every 1,500–3,000 rds; torque barrel clamps 40 in-lbs." },
    BlueprintNodeSeed { part_code: "MPX-UPR-BCG-002", parent_part_code: Some("MPX-UPR-REC-001"), subsystem: "Upper & Short-Stroke Piston", display_name: "Closed-Bolt Rotating BCG & Dual Overhead Recoil Springs", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "Check dual guide rods, extractor spring, and firing pin safety latch." },
    BlueprintNodeSeed { part_code: "MPX-LWR-REC-001", parent_part_code: None, subsystem: "Lower & Folding Stock", display_name: "Ambi AR-Style Lower Receiver (Serialized), Timney/Match Trigger & 1913 Stock", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "ATF serialized lower. Verify MPX-rated trigger bridge/hammer spring for fast 9mm bolt velocity." },
];

const PCC_BT_APC9_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "APC9-UPR-REC-001", parent_part_code: None, subsystem: "Serialized Upper & Hydraulic Buffer", display_name: "Extruded Alloy Upper Receiver (Serialized) & Tri-Lug 9mm Barrel", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "ATF serialized UPPER receiver! Inspect non-reciprocating dual charging handle sled." },
    BlueprintNodeSeed { part_code: "APC9-ACT-BUF-002", parent_part_code: Some("APC9-UPR-REC-001"), subsystem: "Serialized Upper & Hydraulic Buffer", display_name: "Blowback Bolt Carrier, Firing Pin & Integrated Hydraulic Buffer", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: Some(365), armorer_spec_notes: "Inspect hydraulic buffer piston seal for oil weeping and full smooth damping travel!" },
    BlueprintNodeSeed { part_code: "APC9-LWR-MOD-001", parent_part_code: None, subsystem: "Lower & Telescoping Stock", display_name: "Polymer Lower (B&T/Glock/SIG Mag), Ambi Controls & Telescoping Stock", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Check ejector screw tightness and telescoping stock rail lock notches." },
];

const PCC_BLOWBACK_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "PCCB-RCV-BDY-001", parent_part_code: None, subsystem: "Receiver & Barrel", display_name: "Receiver (Serialized), Barrel & Muzzle Thread Protector/Brake", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(25000), service_interval_days: None, armorer_spec_notes: "Inspect feed cone and fixed receiver ejector alignment." },
    BlueprintNodeSeed { part_code: "PCCB-ACT-BLT-002", parent_part_code: Some("PCCB-RCV-BDY-001"), subsystem: "Direct-Blowback Bolt", display_name: "Heavy Blowback Bolt, Out-of-Battery (OOB) Striker Block & Recoil Spring", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(5000), service_interval_days: None, armorer_spec_notes: "SAFETY CRITICAL: Inspect bolt bottom face peening around OOB striker block plunger (CZ Scorpion) to prevent OOB detonation!" },
    BlueprintNodeSeed { part_code: "PCCB-TRG-STK-003", parent_part_code: Some("PCCB-RCV-BDY-001"), subsystem: "Trigger & Stock", display_name: "Trigger Pack, Safety Selector, Magazine Catch & Stock/Brace", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(10000), service_interval_days: None, armorer_spec_notes: "Verify positive SAFE block and crisp magazine drop-free release." },
];

const LL_PEPPERBALL_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "PBL-RCV-BDY-001", parent_part_code: None, subsystem: "Launcher Body & Barrel", display_name: "Launcher Receiver (Serialized), .68 Cal Barrel & Dual-Feed Mag/Hopper", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Swab barrel dry of PAVA powder residue after every deployment; inspect ball detents." },
    BlueprintNodeSeed { part_code: "PBL-HPA-TNK-002", parent_part_code: Some("PBL-RCV-BDY-001"), subsystem: "HPA Air System", display_name: "HPA Cylinder (3000/4500 PSI), Regulator, Pressure Gauge & Burst Disk", criticality: "SAFETY_CRITICAL", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "SAFETY CRITICAL: Track DOT hydrostatic tank test date (5-year cycle) & verify velocity 280–350 FPS!" },
    BlueprintNodeSeed { part_code: "PBL-VLV-ORS-003", parent_part_code: Some("PBL-RCV-BDY-001"), subsystem: "Valve & Seals", display_name: "Pneumatic Bolt/Valve Core, O-Ring Seal Kit & Trigger Safety", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(2500), service_interval_days: Some(180), armorer_spec_notes: "Lubricate O-rings with 100% silicone oil ONLY (never petroleum gun oil!)." },
];

const LL_CEW_TASER_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "CEW-HSG-BDY-001", parent_part_code: None, subsystem: "CEW Handle & Electronics", display_name: "TASER Handle Assembly, Firmware Module & CID Display (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(90), armorer_spec_notes: "Download firing logs & verify latest Axon firmware/clock sync quarterly via dock." },
    BlueprintNodeSeed { part_code: "CEW-PWR-BAT-002", parent_part_code: Some("CEW-HSG-BDY-001"), subsystem: "Power & Ignition", display_name: "Rechargeable Battery Pack / Tactical Power Magazine", criticality: "WEAR_ITEM", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify charge >= 80% prior to shift; replace degraded battery cells per Axon service life." },
    BlueprintNodeSeed { part_code: "CEW-BAY-CRT-003", parent_part_code: Some("CEW-HSG-BDY-001"), subsystem: "Cartridge Bay & Lasers", display_name: "Cartridge Bay Contacts, Dual Lasers, LED Flashlight & ARC/Safety Switch", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(30), armorer_spec_notes: "Perform daily function test (spark/arc check) & inspect duty cartridge expiration dates!" },
];

const CROSSBOW_RECURVE_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "XBR-LMB-RCV-001", parent_part_code: None, subsystem: "Riser & Recurve Limbs", display_name: "Riser, Fiberglass Recurve Limbs & Dissipator String Pads (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: Some(1500), service_interval_days: Some(180), armorer_spec_notes: "No cams or cables — field-serviceable with stringing aid! Cotton-ball test limbs for splinters." },
    BlueprintNodeSeed { part_code: "XBR-DRV-STR-002", parent_part_code: Some("XBR-LMB-RCV-001"), subsystem: "String & Serving", display_name: "Endless-Loop / Flemish Twist Recurve Bowstring & Center Serving", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(400), service_interval_days: Some(365), armorer_spec_notes: "Check brace height gap (1/8\"–1/4\" off REDS bumpers); wax string every 20 shots." },
    BlueprintNodeSeed { part_code: "XBR-TRG-ADF-003", parent_part_code: Some("XBR-LMB-RCV-001"), subsystem: "Rail, Trigger & Crank", display_name: "Mainframe Rail, Guardian Anti-Dry-Fire Trigger, Charger Crank & Scope", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: Some(1000), service_interval_days: Some(365), armorer_spec_notes: "Verify Guardian ADF catch resets cleanly and scope mount screws are witness-marked." },
];

const BOW_COMPOUND_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "BOW-RSR-LMB-001", parent_part_code: None, subsystem: "Riser & Split Limbs", display_name: "CNC Machined Riser (Serialized), Split Limbs & Limb Pockets/Bolts", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Record draw weight (lbs) & draw length (in); cotton-ball test limbs for delamination." },
    BlueprintNodeSeed { part_code: "BOW-DRV-CAM-002", parent_part_code: Some("BOW-RSR-LMB-001"), subsystem: "Cams, String & Cables", display_name: "Binary/SwitchWeight Cams, Main Bowstring, Buss/Control Cables & D-Loop", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: Some(2000), service_interval_days: Some(730), armorer_spec_notes: "Check cam timing at full draw, peep sight serving, and D-loop wear; wax string regularly." },
    BlueprintNodeSeed { part_code: "BOW-ACC-SGT-003", parent_part_code: Some("BOW-RSR-LMB-001"), subsystem: "Sight, Rest & Stabilizer", display_name: "Drop-Away Arrow Rest, Multi-Pin/Slider Sight, Peep & Stabilizer", criticality: "OPTIC_ACCESSORY", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify paper-tune bullet hole & rest cord timing." },
];

const KNIFE_OTF_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "OTF-BLD-CHS-001", parent_part_code: None, subsystem: "Blade & Chassis", display_name: "M390/S30V OTF Blade & Billet Aluminum Chassis (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Flush internal track with RemOil/compressed air to clear pocket lint; check blade edge." },
    BlueprintNodeSeed { part_code: "OTF-ACT-SPR-002", parent_part_code: Some("OTF-BLD-CHS-001"), subsystem: "Dual-Action Drive", display_name: "Thumb Slider Switch, Main Firing Spring, Spring Carrier & Locking Gates", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify crisp lockup in both deployed and retracted positions; check off-track reset." },
    BlueprintNodeSeed { part_code: "OTF-ACC-CLP-003", parent_part_code: Some("OTF-BLD-CHS-001"), subsystem: "Hardware & Glass Breaker", display_name: "Pocket Clip, Tungsten Glass Breaker & Proprietary Chassis Screws", criticality: "STRUCTURAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify glass breaker stud tight and clip tension intact." },
];

const OPTIC_LPVO_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "LPVO-TUB-BDY-001", parent_part_code: None, subsystem: "30mm/34mm Tube & Glass", display_name: "30mm/34mm Main Tube (Serialized), ED Lenses & Argon/Nitrogen Seal", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Verify zero tube crush from over-torqued rings (max 18 in-lbs); check lens coatings." },
    BlueprintNodeSeed { part_code: "LPVO-ELC-RET-002", parent_part_code: Some("LPVO-TUB-BDY-001"), subsystem: "Magnification & Illumination", display_name: "FFP/SFP Illuminated Reticle, Throw Lever, CR2032 Battery & Turrets", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "Replace CR2032 battery annually; verify daylight-bright emitter and turret zero-stop." },
    BlueprintNodeSeed { part_code: "LPVO-MNT-CTL-003", parent_part_code: Some("LPVO-TUB-BDY-001"), subsystem: "Cantilever Mount", display_name: "One-Piece Cantilever Mount, Cross-Bolts & Flip Caps", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Level reticle to receiver flat; torque ring caps 18 in-lbs, rail clamp 65 in-lbs; witness-mark!" },
];

const OPTIC_THERMAL_NVG_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "NVG-TUB-COR-001", parent_part_code: None, subsystem: "Core / Intensifier Tube", display_name: "Gen3 Image Intensifier Tube / Uncooled Thermal Microbolometer (Serialized)", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "SENSITIVE/ITAR ITEM: Store with lens caps ON & batteries REMOVED! Inspect for blems/dead pixels." },
    BlueprintNodeSeed { part_code: "NVG-LNS-OPT-002", parent_part_code: Some("NVG-TUB-COR-001"), subsystem: "Optics & Purge", display_name: "Germanium / Multi-Coated Objective, Diopter Eyepiece & Purge Seal", criticality: "SAFETY_CRITICAL", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(365), armorer_spec_notes: "NEVER expose NVG tube to bright daylight unpowered/uncapped; protect Germanium thermal lens." },
    BlueprintNodeSeed { part_code: "NVG-PWR-MNT-003", parent_part_code: Some("NVG-TUB-COR-001"), subsystem: "Power & Mounting", display_name: "Battery Pack (AA/CR123A/APS), IR Illuminator & QD/Helmet Dovetail Mount", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(90), armorer_spec_notes: "Use Lithium AA/CR123A ONLY (alkaline leaks destroy boards!); check tether lanyard." },
];

const LIGHT_IR_LASER_NODES: &[BlueprintNodeSeed] = &[
    BlueprintNodeSeed { part_code: "WML-HSG-BDY-001", parent_part_code: None, subsystem: "Emitter Housing", display_name: "Anodized/Polymer Body (Serialized), High-Candela LED / Vis+IR Laser Emitter", criticality: "SERIALIZED_MAJOR", is_serialized: true, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Check Class 3B IR laser safety blue screw & co-aligned visible/IR zero." },
    BlueprintNodeSeed { part_code: "WML-PWR-SWC-002", parent_part_code: Some("WML-HSG-BDY-001"), subsystem: "Power & Switching", display_name: "CR123A / 18650 Battery, Tailcap, Remote Pressure Tape Switch & Rail Mount", criticality: "WEAR_ITEM", is_serialized: false, service_interval_rounds: None, service_interval_days: Some(180), armorer_spec_notes: "Clean lens carbon fouling; replace batteries semi-annually; verify remote plug seating." },
];

const BLUEPRINT_SEEDS: &[BlueprintSeed] = &[
    // --- Core 19 Blueprints (IDs preserved verbatim for backward compatibility) ---
    BlueprintSeed { id: "BP-AR15-DI", code: "BP-AR15-DI", name: "AR-15 / M4 Direct Impingement Carbine & Rifle", platform_category: "rifle", description: "Complete 40-node armorer blueprint for Mil-Spec Direct Impingement AR-15/M4 rifles & carbines.", nodes: AR15_DI_NODES },
    BlueprintSeed { id: "BP-AR15-PISTON", code: "BP-AR15-PISTON", name: "AR-15 Short-Stroke Piston Rifle", platform_category: "rifle", description: "Short-stroke gas piston AR-15 blueprint (LWRC, HK416, PWS) with regulator & op-rod.", nodes: AR15_PISTON_NODES },
    BlueprintSeed { id: "BP-AR10-DI", code: "BP-AR10-DI", name: "AR-10 / SR-25 (.308 / 6.5 CM) Precision Semi-Auto", platform_category: "rifle", description: "Large-frame SR-25/DPMS DMR rifle blueprint with high-pressure bolt & adjustable gas tracking.", nodes: AR10_DI_NODES },
    BlueprintSeed { id: "BP-PISTOL-GLOCK", code: "BP-PISTOL-GLOCK", name: "Striker-Fired Pistol (Glock Gen 3/4/5 Pattern)", platform_category: "pistol", description: "24-node Glock armorer blueprint with dry-channel rules, RSA intervals, and MOS screw specs.", nodes: PISTOL_GLOCK_NODES },
    BlueprintSeed { id: "BP-PISTOL-MODULAR", code: "BP-PISTOL-MODULAR", name: "Modular FCU Striker Pistol (SIG P320 Pattern)", platform_category: "pistol", description: "Separates serialized Fire Control Unit (FCU) chassis from interchangeable grip modules and slides.", nodes: PISTOL_MODULAR_NODES },
    BlueprintSeed { id: "BP-PISTOL-HAMMER", code: "BP-PISTOL-HAMMER", name: "Hammer-Fired Pistol (General DA/SA & SA)", platform_category: "pistol", description: "General hammer-fired pistol blueprint covering barrel links/locking blocks, sear & decocker.", nodes: PISTOL_HAMMER_NODES },
    BlueprintSeed { id: "BP-REVOLVER-DA", code: "BP-REVOLVER-DA", name: "Double-Action Revolver (General Pattern)", platform_category: "revolver", description: "DA revolver blueprint tracking cylinder timing, crane alignment, forcing cone, and lockwork.", nodes: REVOLVER_DA_NODES },
    BlueprintSeed { id: "BP-SHOTGUN-PUMP", code: "BP-SHOTGUN-PUMP", name: "Pump-Action Shotgun (Remington 870 Pattern)", platform_category: "shotgun", description: "Duty pump shotgun blueprint covering dual action bars, shell latches, extractor, and trigger plate.", nodes: SHOTGUN_PUMP_NODES },
    BlueprintSeed { id: "BP-SHOTGUN-SEMI", code: "BP-SHOTGUN-SEMI", name: "Semi-Auto Shotgun (Benelli M4 ARGO Pattern)", platform_category: "shotgun", description: "Gas semi-auto tactical shotgun blueprint with dual ARGO pistons & recoil tube wear intervals.", nodes: SHOTGUN_SEMI_NODES },
    BlueprintSeed { id: "BP-RIFLE-BOLT", code: "BP-RIFLE-BOLT", name: "Bolt-Action Precision/Sporting Rifle (Remington 700 Pattern)", platform_category: "rifle", description: "Precision bolt rifle blueprint tracking barrel life, action screw torque specs, and trigger weight.", nodes: RIFLE_BOLT_NODES },
    BlueprintSeed { id: "BP-RIFLE-RIMFIRE", code: "BP-RIFLE-RIMFIRE", name: "Rimfire Semi-Auto Training Rifle (Ruger 10/22 Pattern)", platform_category: "rifle", description: "Rimfire training & hunter-education rifle blueprint with V-block, bolt buffer, and extractor.", nodes: RIFLE_RIMFIRE_NODES },
    BlueprintSeed { id: "BP-RIFLE-LEVER", code: "BP-RIFLE-LEVER", name: "Lever-Action Rifle (Marlin / Henry / Winchester)", platform_category: "rifle", description: "Lever-action rifle blueprint covering finger lever linkage, locking bolt, and tubular magazine.", nodes: RIFLE_LEVER_NODES },
    BlueprintSeed { id: "BP-PCC-SMG", code: "BP-PCC-SMG", name: "Submachine Gun — Roller-Delayed (HK MP5 Pattern)", platform_category: "smg_pcc", description: "HK MP5 roller-delayed SMG/PCC blueprint with bolt gap spec, locking piece, and trigger pack.", nodes: PCC_SMG_NODES },
    BlueprintSeed { id: "BP-LAUNCHER-LL", code: "BP-LAUNCHER-LL", name: "40mm / 37mm Less-Lethal Launcher", platform_category: "launcher", description: "40mm/37mm less-lethal launcher blueprint covering barrel latch, breech, DAO trigger & sight.", nodes: LAUNCHER_LL_NODES },
    BlueprintSeed { id: "BP-CROSSBOW", code: "BP-CROSSBOW", name: "Compound Crossbow (Ravin / TenPoint Pattern)", platform_category: "crossbow", description: "Compound crossbow blueprint tracking limb inspection, string/cable cycles, ADF & crank.", nodes: CROSSBOW_NODES },
    BlueprintSeed { id: "BP-KNIFE-FIXED", code: "BP-KNIFE-FIXED", name: "Marksman / Tactical Fixed-Blade Knife", platform_category: "knife", description: "Fixed-blade field knife blueprint tracking steel alloy, edge geometry, scales & sheath retention.", nodes: KNIFE_FIXED_NODES },
    BlueprintSeed { id: "BP-KNIFE-FOLDER", code: "BP-KNIFE-FOLDER", name: "Tactical / Field Folding Knife", platform_category: "knife", description: "Folding knife blueprint tracking pivot bearings, lock-bar engagement, detent & clip hardware.", nodes: KNIFE_FOLDER_NODES },
    BlueprintSeed { id: "BP-OPTIC", code: "BP-OPTIC", name: "Optic / Red Dot / Prism Sight", platform_category: "optic", description: "Optical sighting blueprint with mandatory 365-day battery replacement tracking & mount torque.", nodes: OPTIC_NODES },
    BlueprintSeed { id: "BP-SUPPRESSOR", code: "BP-SUPPRESSOR", name: "NFA Suppressor / Silencer", platform_category: "suppressor", description: "NFA suppressor blueprint tracking serialized tube, baffle erosion, QD mount & concentricity.", nodes: SUPPRESSOR_NODES },

    // --- Phase 2 Model/Platform-Specific Blueprints (+44 = 63 Total!) ---
    // Pistols (14)
    BlueprintSeed { id: "BP-PISTOL-GLOCK-GEN5-MOS", code: "BP-PISTOL-GLOCK-GEN5-MOS", name: "Glock Gen5 MOS Optics-Ready Pistol", platform_category: "pistol", description: "Gen5 MOS specific blueprint: Marksman barrel, ambi slide stop, linear trigger spring & MOS screw clearance.", nodes: PISTOL_GLOCK_GEN5_MOS_NODES },
    BlueprintSeed { id: "BP-PISTOL-SIG-P365", code: "BP-PISTOL-SIG-P365", name: "SIG Sauer P365 / P365XL / X-Macro Modular Pistol", platform_category: "pistol", description: "Micro-compact serialized FCU architecture with 2,500-rd RSA & interchangeable grip modules.", nodes: PISTOL_SIG_P365_NODES },
    BlueprintSeed { id: "BP-PISTOL-SW-MP2", code: "BP-PISTOL-SW-MP2", name: "Smith & Wesson M&P 2.0 Striker Pistol", platform_category: "pistol", description: "M&P 2.0 stainless chassis, sear deactivation lever, C.O.R.E. optics cut & flat duty trigger.", nodes: PISTOL_SW_MP2_NODES },
    BlueprintSeed { id: "BP-PISTOL-WALTHER-PDP", code: "BP-PISTOL-WALTHER-PDP", name: "Walther PDP Performance Duty Pistol", platform_category: "pistol", description: "Walther PDP with Performance Duty Trigger (PDT), stepped-chamber barrel & 2.0 optic footprint.", nodes: PISTOL_WALTHER_PDP_NODES },
    BlueprintSeed { id: "BP-PISTOL-ECHELON-COG", code: "BP-PISTOL-ECHELON-COG", name: "Springfield Echelon (Serialized COG Chassis)", platform_category: "pistol", description: "Central Operating Group (COG) serialized chassis & Variable Interface System (VIS) direct optics pins.", nodes: PISTOL_ECHELON_COG_NODES },
    BlueprintSeed { id: "BP-PISTOL-CZ-P10", code: "BP-PISTOL-CZ-P10", name: "CZ P-10 C / F Striker-Fired Pistol", platform_category: "pistol", description: "CZ P-10 striker platform featuring rotating striker block safety & CHF barrel.", nodes: PISTOL_CZ_P10_NODES },
    BlueprintSeed { id: "BP-PISTOL-FN-509", code: "BP-PISTOL-FN-509", name: "FN 509 / 509 Tactical Duty Pistol", platform_category: "pistol", description: "FN 509 conical striker, low-profile optics mounting system & dual-spring suppressed tuning.", nodes: PISTOL_FN_509_NODES },
    BlueprintSeed { id: "BP-PISTOL-1911-GOV", code: "BP-PISTOL-1911-GOV", name: "1911 Government / Commander Pistol", platform_category: "pistol", description: "Classic 1911 single-stack blueprint: barrel bushing, swinging link, 3-leaf sear spring & internal extractor.", nodes: PISTOL_1911_GOV_NODES },
    BlueprintSeed { id: "BP-PISTOL-2011-DS", code: "BP-PISTOL-2011-DS", name: "2011 Double-Stack Duty Pistol (Staccato Pattern)", platform_category: "pistol", description: "Staccato 2011 modular sub-frame/grip, bull barrel, Dawson tool-less guide rod & DPO optics.", nodes: PISTOL_2011_DS_NODES },
    BlueprintSeed { id: "BP-PISTOL-BERETTA-92", code: "BP-PISTOL-BERETTA-92", name: "Beretta 92FS / M9 / M9A4 Pistol", platform_category: "pistol", description: "Open-top slide DA/SA blueprint tracking Gen 3 falling locking block & trigger return spring intervals.", nodes: PISTOL_BERETTA_92_NODES },
    BlueprintSeed { id: "BP-PISTOL-SIG-P226", code: "BP-PISTOL-SIG-P226", name: "SIG Sauer P226 / P229 Classic DA/SA Pistol", platform_category: "pistol", description: "Alloy-frame P-series blueprint with SRT sear, decocking lever, braided recoil spring & rail greasing.", nodes: PISTOL_SIG_P226_NODES },
    BlueprintSeed { id: "BP-PISTOL-CZ-75", code: "BP-PISTOL-CZ-75", name: "CZ 75 / SP-01 / Shadow 2 Steel Pistol", platform_category: "pistol", description: "Slide-in-frame steel pistol blueprint tracking slide stop cross-pin & firing pin roll pin wear.", nodes: PISTOL_CZ_75_NODES },
    BlueprintSeed { id: "BP-PISTOL-HK-VP9", code: "BP-PISTOL-HK-VP9", name: "H&K VP9 / SFP9 Striker Pistol", platform_category: "pistol", description: "H&K VP9 ergonomic modular grip panels, paddle mag release, charging supports & striker drop safety.", nodes: PISTOL_HK_VP9_NODES },
    BlueprintSeed { id: "BP-PISTOL-RUGER-MK4", code: "BP-PISTOL-RUGER-MK4", name: "Ruger Mark IV .22 LR Training Pistol", platform_category: "pistol", description: "Push-button takedown rimfire training pistol with serialized tubular upper receiver.", nodes: PISTOL_RUGER_MK4_NODES },
    // Revolvers (3)
    BlueprintSeed { id: "BP-REVOLVER-SW-KLN", code: "BP-REVOLVER-SW-KLN", name: "Smith & Wesson K/L/N-Frame Revolver", platform_category: "revolver", description: "S&W revolver blueprint tracking sideplate lockwork, strain screw, rebound slide & B/C gap.", nodes: REVOLVER_SW_KLN_NODES },
    BlueprintSeed { id: "BP-REVOLVER-RUGER-GP100", code: "BP-REVOLVER-RUGER-GP100", name: "Ruger GP100 / SP101 Solid-Frame Revolver", platform_category: "revolver", description: "Solid-wall Ruger frame with triple-locking crane, removable trigger guard assembly & transfer bar.", nodes: REVOLVER_RUGER_GP100_NODES },
    BlueprintSeed { id: "BP-REVOLVER-SA", code: "BP-REVOLVER-SA", name: "Single-Action Revolver (Colt SAA / Ruger Blackhawk)", platform_category: "revolver", description: "Single-action revolver blueprint covering loading gate, base pin, pawl/hand & flat mainspring.", nodes: REVOLVER_SA_NODES },
    // Rifles — Tactical / Battle / Semi-Auto (7)
    BlueprintSeed { id: "BP-RIFLE-SIG-MCX", code: "BP-RIFLE-SIG-MCX", name: "SIG Sauer MCX Spear LT / Virtus Piston Rifle", platform_category: "rifle", description: "Bufferless short-stroke piston MCX with dual overhead recoil springs, barrel clamps & 1913 stock.", nodes: RIFLE_SIG_MCX_NODES },
    BlueprintSeed { id: "BP-RIFLE-FN-SCAR", code: "BP-RIFLE-FN-SCAR", name: "FN SCAR 16S / 17S Monolithic Piston Rifle", platform_category: "rifle", description: "Serialized monolithic extruded upper, heavy steel carrier, NRCH sled & 2-pos gas regulator.", nodes: RIFLE_FN_SCAR_NODES },
    BlueprintSeed { id: "BP-RIFLE-AK-PATTERN", code: "BP-RIFLE-AK-PATTERN", name: "AK-47 / AKM / AK-74 Long-Stroke Piston Rifle", platform_category: "rifle", description: "Long-stroke Kalashnikov pattern covering trunnion rivets, rotating bolt, gas tube & retainer plate.", nodes: RIFLE_AK_PATTERN_NODES },
    BlueprintSeed { id: "BP-RIFLE-TAVOR-X95", code: "BP-RIFLE-TAVOR-X95", name: "IWI Tavor X95 Bullpup Rifle", platform_category: "rifle", description: "Long-stroke piston bullpup with serialized receiver core, reversible bolt & drop-in trigger pack.", nodes: RIFLE_TAVOR_X95_NODES },
    BlueprintSeed { id: "BP-RIFLE-M1A-M14", code: "BP-RIFLE-M1A-M14", name: "Springfield M1A / M14 7.62 Battle Rifle", platform_category: "rifle", description: "Short-stroke gas cylinder & spindle valve, op-rod, roller bolt & stock draw-pressure tracking.", nodes: RIFLE_M1A_M14_NODES },
    BlueprintSeed { id: "BP-RIFLE-M1-GARAND", code: "BP-RIFLE-M1-GARAND", name: "M1 Garand .30-06 Service Rifle", platform_category: "rifle", description: "Historic USGI service rifle tracking en-bloc clip latch, M2-spec gas cylinder & op-rod spring.", nodes: RIFLE_M1_GARAND_NODES },
    BlueprintSeed { id: "BP-RIFLE-MINI14", code: "BP-RIFLE-MINI14", name: "Ruger Mini-14 Tactical / Correctional Rifle", platform_category: "rifle", description: "Garand-style operating slide & fixed gas pipe rifle widely fielded by correctional perimeter units.", nodes: RIFLE_MINI14_NODES },
    // Rifles — Precision / Sporting / Rimfire / Muzzleloader (5)
    BlueprintSeed { id: "BP-RIFLE-TIKKA-T3X", code: "BP-RIFLE-TIKKA-T3X", name: "Tikka T3x / TAC A1 Precision Bolt Rifle", platform_category: "rifle", description: "70-degree two-lug bolt action with steel recoil lug, Sako extractor & TAC A1 folding chassis.", nodes: RIFLE_TIKKA_T3X_NODES },
    BlueprintSeed { id: "BP-RIFLE-SAVAGE-110", code: "BP-RIFLE-SAVAGE-110", name: "Savage Model 110 AccuTrigger Precision Rifle", platform_category: "rifle", description: "Floating bolt head, barrel-nut headspace system, AccuTrigger safety blade & AccuStock rail.", nodes: RIFLE_SAVAGE_110_NODES },
    BlueprintSeed { id: "BP-RIFLE-MAUSER-98", code: "BP-RIFLE-MAUSER-98", name: "Mauser 98 Controlled-Round Feed Rifle", platform_category: "rifle", description: "Full-length claw extractor, 3rd safety lug & 3-position shroud safety CRF bolt action.", nodes: RIFLE_MAUSER_98_NODES },
    BlueprintSeed { id: "BP-RIFLE-RIMFIRE-BOLT", code: "BP-RIFLE-RIMFIRE-BOLT", name: "Rimfire Bolt-Action Precision Rifle (CZ 457 / Savage Mk II)", platform_category: "rifle", description: "Precision .22 LR / .17 HMR bolt rifle with dual extractors, rimfire firing pin & match trigger.", nodes: RIFLE_RIMFIRE_BOLT_NODES },
    BlueprintSeed { id: "BP-RIFLE-MUZZLELOADER", code: "BP-RIFLE-MUZZLELOADER", name: "Inline Muzzleloader (CVA / Traditions .50 Cal)", platform_category: "rifle", description: "Break-action inline muzzleloader tracking quick-release breech plug erosion & 209 primer bushing.", nodes: RIFLE_MUZZLELOADER_NODES },
    // Shotguns (4)
    BlueprintSeed { id: "BP-SHOTGUN-MOSSBERG-590", code: "BP-SHOTGUN-MOSSBERG-590", name: "Mossberg 500 / 590A1 Duty Pump Shotgun", platform_category: "shotgun", description: "Alloy receiver, tang safety, dual extractors, cartridge stop/interrupter & open elevator.", nodes: SHOTGUN_MOSSBERG_590_NODES },
    BlueprintSeed { id: "BP-SHOTGUN-BERETTA-1301", code: "BP-SHOTGUN-BERETTA-1301", name: "Beretta 1301 Tactical B-Link Semi-Auto Shotgun", platform_category: "shotgun", description: "Ultra-fast B-Link self-cleaning gas system, rotating bolt head & Pro-Lifter.", nodes: SHOTGUN_BERETTA_1301_NODES },
    BlueprintSeed { id: "BP-SHOTGUN-INERTIA", code: "BP-SHOTGUN-INERTIA", name: "Inertia-Driven Semi-Auto Shotgun (Benelli M2 / SBE3)", platform_category: "shotgun", description: "Gas-free inertia bolt spring & rotating locking head with stock recoil tube maintenance.", nodes: SHOTGUN_INERTIA_NODES },
    BlueprintSeed { id: "BP-SHOTGUN-OVERUNDER", code: "BP-SHOTGUN-OVERUNDER", name: "Over/Under Sporting Shotgun (Browning Citori / Beretta 686)", platform_category: "shotgun", description: "Boxlock over/under tracking hinge pin wear, dual ejectors, choke tubes & selective trigger.", nodes: SHOTGUN_OVERUNDER_NODES },
    // SMG / PCC & Less-Lethal (5)
    BlueprintSeed { id: "BP-PCC-SIG-MPX", code: "BP-PCC-SIG-MPX", name: "SIG Sauer MPX Short-Stroke Piston 9mm PCC", platform_category: "smg_pcc", description: "Closed-bolt short-stroke tappet gas piston 9mm PCC with dual overhead recoil springs.", nodes: PCC_SIG_MPX_NODES },
    BlueprintSeed { id: "BP-PCC-BT-APC9", code: "BP-PCC-BT-APC9", name: "B&T APC9 Pro Hydraulic-Buffered SMG/PCC", platform_category: "smg_pcc", description: "Serialized extruded upper, hydraulic recoil buffer & non-reciprocating dual charging handles.", nodes: PCC_BT_APC9_NODES },
    BlueprintSeed { id: "BP-PCC-BLOWBACK", code: "BP-PCC-BLOWBACK", name: "Direct-Blowback PCC (CZ Scorpion / AR-9 / Ruger PC)", platform_category: "smg_pcc", description: "Direct blowback PCC tracking heavy bolt, out-of-battery striker block & fixed ejector.", nodes: PCC_BLOWBACK_NODES },
    BlueprintSeed { id: "BP-LL-PEPPERBALL", code: "BP-LL-PEPPERBALL", name: "PepperBall VKS / FTC HPA Less-Lethal Launcher", platform_category: "launcher", description: ".68 Cal HPA launcher tracking cylinder hydrostatic dates, regulator velocity & silicone O-rings.", nodes: LL_PEPPERBALL_NODES },
    BlueprintSeed { id: "BP-LL-CEW-TASER", code: "BP-LL-CEW-TASER", name: "Axon TASER 7 / TASER 10 Conducted Energy Weapon", platform_category: "launcher", description: "CEW blueprint tracking dock firmware sync, rechargeable battery health, bay contacts & cartridge expiry.", nodes: LL_CEW_TASER_NODES },
    // Sporting Archery, OTF Knives, LPVO, Thermal/NVG, Lights/Lasers (6)
    BlueprintSeed { id: "BP-CROSSBOW-RECURVE", code: "BP-CROSSBOW-RECURVE", name: "Recurve Crossbow (Excalibur Pattern)", platform_category: "crossbow", description: "Camless recurve crossbow tracking limb integrity, endless-loop string brace height & Guardian ADF.", nodes: CROSSBOW_RECURVE_NODES },
    BlueprintSeed { id: "BP-BOW-COMPOUND", code: "BP-BOW-COMPOUND", name: "Compound Bow (Mathews / Hoyt / PSE)", platform_category: "crossbow", description: "Compound bow blueprint tracking riser, split limbs, binary cams, string/cables & drop-away rest.", nodes: BOW_COMPOUND_NODES },
    BlueprintSeed { id: "BP-KNIFE-OTF", code: "BP-KNIFE-OTF", name: "Out-The-Front (OTF) Automatic Tactical Knife", platform_category: "knife", description: "Dual-action OTF knife blueprint tracking internal spring carrier, locking gates & lint flushing.", nodes: KNIFE_OTF_NODES },
    BlueprintSeed { id: "BP-OPTIC-LPVO", code: "BP-OPTIC-LPVO", name: "Low Power Variable Optic (LPVO 1-6x / 1-8x / 1-10x)", platform_category: "optic", description: "Variable magnification scope blueprint tracking FFP illumination, throw lever & cantilever torque.", nodes: OPTIC_LPVO_NODES },
    BlueprintSeed { id: "BP-OPTIC-THERMAL-NVG", code: "BP-OPTIC-THERMAL-NVG", name: "Thermal Scope / Night Vision Monocular (PVS-14 / Thermion)", platform_category: "optic", description: "ITAR/sensitive thermal & Gen3 NVG blueprint tracking tube/core integrity, lithium battery rules & mounts.", nodes: OPTIC_THERMAL_NVG_NODES },
    BlueprintSeed { id: "BP-LIGHT-IR-LASER", code: "BP-LIGHT-IR-LASER", name: "Weapon-Mounted Light / IR Aiming Laser (SureFire / PEQ-15)", platform_category: "optic", description: "Weapon light & visible/IR laser blueprint tracking emitter bezel, battery cycles & pressure switch.", nodes: LIGHT_IR_LASER_NODES },
];

// ============================================================================
// 4. PRE-POPULATED ASSET PATTERNS CATALOG (126 POPULAR MODELS)
// ============================================================================

macro_rules! pat {
    ($code:expr, $name:expr, $cat:expr, $sub:expr, $mfr:expr, $mdl:expr, $cal:expr, $act:expr, $bbl:expr, $oal:expr, $wt:expr, $fin:expr, $bp:expr, $nfa:expr, $notes:expr, $tags:expr) => {
        AssetPatternSeed {
            id: concat!("pat-", $code),
            code: $code,
            name: $name,
            category: $cat,
            subcategory: $sub,
            manufacturer_name: $mfr,
            model: $mdl,
            caliber_name: $cal,
            action_type: $act,
            barrel_length_in: $bbl,
            overall_length_in: $oal,
            weight_oz: $wt,
            finish: $fin,
            blueprint_id: $bp,
            nfa_regulated: $nfa,
            notes: $notes,
            tags: $tags,
        }
    };
}

const ASSET_PATTERN_SEEDS: &[AssetPatternSeed] = &[
    // --- GLOCK & STRIKER PISTOLS (24) ---
    pat!("GLK-17-G5-MOS", "Glock 17 Gen5 MOS (9mm)", "pistol", "Duty Striker Pistol", "Glock", "G17 Gen5 MOS", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.49), Some(7.95), Some(25.0), "nDLC Matte Black", "BP-PISTOL-GLOCK-GEN5-MOS", false, "Full-size LE duty sidearm with MOS optics cut.", &["duty", "9mm", "mos", "le"]),
    pat!("GLK-19-G5-MOS", "Glock 19 Gen5 MOS (9mm)", "pistol", "Compact Duty Pistol", "Glock", "G19 Gen5 MOS", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.02), Some(7.28), Some(23.6), "nDLC Matte Black", "BP-PISTOL-GLOCK-GEN5-MOS", false, "Compact patrol & plainclothes detective sidearm.", &["compact", "9mm", "mos", "le"]),
    pat!("GLK-21-G5-MOS", "Glock 21 Gen5 MOS (.45 ACP)", "pistol", "Duty Striker Pistol", "Glock", "G21 Gen5 MOS", Some(".45 ACP"), "Striker-Fired Semi-Auto", Some(4.61), Some(8.07), Some(29.3), "nDLC Matte Black", "BP-PISTOL-GLOCK-GEN5-MOS", false, "Full-size .45 ACP duty pistol.", &["duty", "45acp", "mos"]),
    pat!("GLK-22-G5-MOS", "Glock 22 Gen5 MOS (.40 S&W)", "pistol", "Duty Striker Pistol", "Glock", "G22 Gen5 MOS", Some(".40 S&W"), "Striker-Fired Semi-Auto", Some(4.49), Some(7.95), Some(28.5), "nDLC Matte Black", "BP-PISTOL-GLOCK-GEN5-MOS", false, "Legacy .40 S&W patrol duty sidearm.", &["duty", "40sw", "le"]),
    pat!("GLK-26-G5", "Glock 26 Gen5 Subcompact (9mm)", "pistol", "Backup / Concealed Pistol", "Glock", "G26 Gen5", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(3.43), Some(6.42), Some(21.7), "nDLC Matte Black", "BP-PISTOL-GLOCK", false, "Subcompact backup handgun compatible with G17/G19 mags.", &["backup", "9mm", "subcompact"]),
    pat!("GLK-34-G5-MOS", "Glock 34 Gen5 MOS Tactical (9mm)", "pistol", "Competition / Tactical Pistol", "Glock", "G34 Gen5 MOS", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(5.31), Some(8.74), Some(26.2), "nDLC Matte Black", "BP-PISTOL-GLOCK-GEN5-MOS", false, "Long-slide tactical & instructor pistol.", &["tactical", "9mm", "mos"]),
    pat!("GLK-43X-MOS", "Glock 43X MOS Slimline (9mm)", "pistol", "Plainclothes / Backup Pistol", "Glock", "G43X MOS", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(3.41), Some(6.50), Some(18.7), "nDLC Matte Black", "BP-PISTOL-GLOCK-GEN5-MOS", false, "Slimline RMSc optic-ready investigative carry.", &["concealed", "9mm", "slimline"]),
    pat!("GLK-45-G5-MOS", "Glock 45 Gen5 MOS Crossover (9mm)", "pistol", "Duty Striker Pistol", "Glock", "G45 Gen5 MOS", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.02), Some(7.44), Some(24.5), "nDLC Matte Black", "BP-PISTOL-GLOCK-GEN5-MOS", false, "G19 slide on G17 full-size grip frame.", &["duty", "9mm", "mos", "le"]),
    pat!("GLK-47-G5-MOS", "Glock 47 Gen5 MOS Patrol (9mm)", "pistol", "Duty Striker Pistol", "Glock", "G47 Gen5 MOS", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.49), Some(7.95), Some(25.9), "nDLC Matte Black", "BP-PISTOL-GLOCK-GEN5-MOS", false, "Modular G19-length recoil assembly w/ G17 sight radius.", &["duty", "9mm", "mos", "mshp"]),
    pat!("GLK-48-MOS", "Glock 48 MOS Slimline (9mm)", "pistol", "Plainclothes Pistol", "Glock", "G48 MOS", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.17), Some(7.28), Some(20.7), "nDLC Matte Black", "BP-PISTOL-GLOCK-GEN5-MOS", false, "Slimline 4.17\" barrel detective sidearm.", &["concealed", "9mm", "slimline"]),
    pat!("SIG-P320-M17", "SIG Sauer P320 M17 Service (9mm)", "pistol", "Modular FCU Duty Pistol", "SIG Sauer", "P320 M17", Some("9x19mm Parabellum"), "Modular Striker Semi-Auto", Some(4.70), Some(8.00), Some(29.6), "Coyote PVD", "BP-PISTOL-MODULAR", false, "Full-size modular FCU service pistol w/ manual safety.", &["modular", "9mm", "fcu", "duty"]),
    pat!("SIG-P320-M18", "SIG Sauer P320 M18 Carry (9mm)", "pistol", "Modular FCU Duty Pistol", "SIG Sauer", "P320 M18", Some("9x19mm Parabellum"), "Modular Striker Semi-Auto", Some(3.90), Some(7.20), Some(28.1), "Coyote PVD", "BP-PISTOL-MODULAR", false, "Carry-length modular FCU service pistol.", &["modular", "9mm", "fcu", "carry"]),
    pat!("SIG-P320-XCARRY", "SIG Sauer P320 X-Carry Pro (9mm)", "pistol", "Modular FCU Duty Pistol", "SIG Sauer", "P320 X-Carry Pro", Some("9x19mm Parabellum"), "Modular Striker Semi-Auto", Some(3.90), Some(7.40), Some(27.0), "Nitron Black", "BP-PISTOL-MODULAR", false, "LE optics-ready X-Series flat trigger carry pistol.", &["modular", "9mm", "le"]),
    pat!("SIG-P365-XL", "SIG Sauer P365 XL (9mm)", "pistol", "Micro-Compact FCU Pistol", "SIG Sauer", "P365 XL", Some("9x19mm Parabellum"), "Modular Striker Semi-Auto", Some(3.70), Some(6.60), Some(20.7), "Nitron Black", "BP-PISTOL-SIG-P365", false, "Plainclothes & backup modular micro-compact.", &["compact", "9mm", "fcu"]),
    pat!("SW-MP9-20-OR", "Smith & Wesson M&P9 M2.0 Optics-Ready (9mm)", "pistol", "Duty Striker Pistol", "Smith & Wesson", "M&P9 M2.0 OR", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.25), Some(7.40), Some(25.3), "Armornite Black", "BP-PISTOL-SW-MP2", false, "Flat-face duty trigger w/ C.O.R.E. optics mounting system.", &["duty", "9mm", "le"]),
    pat!("SW-MP40-20", "Smith & Wesson M&P40 M2.0 (.40 S&W)", "pistol", "Duty Striker Pistol", "Smith & Wesson", "M&P40 M2.0", Some(".40 S&W"), "Striker-Fired Semi-Auto", Some(4.25), Some(7.40), Some(25.9), "Armornite Black", "BP-PISTOL-SW-MP2", false, "Legacy .40 S&W M&P duty pistol.", &["duty", "40sw"]),
    pat!("WAL-PDP-FS45", "Walther PDP Full Size 4.5\" (9mm)", "pistol", "Duty Striker Pistol", "Walther", "PDP Full Size 4.5\"", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.50), Some(8.00), Some(25.4), "Tenifer Matte Black", "BP-PISTOL-WALTHER-PDP", false, "Performance Duty Trigger & optics-ready 2.0 slide.", &["duty", "9mm", "le"]),
    pat!("SPR-ECHELON", "Springfield Armory Echelon 4.5\" (9mm)", "pistol", "Modular COG Duty Pistol", "Springfield Armory", "Echelon 4.5F", Some("9x19mm Parabellum"), "Modular Striker Semi-Auto", Some(4.50), Some(8.00), Some(23.9), "Melonite Black", "BP-PISTOL-ECHELON-COG", false, "Serialized COG chassis & VIS direct-mount optic pins.", &["modular", "9mm", "cog"]),
    pat!("CZ-P10C-OR", "CZ P-10 C Optics-Ready (9mm)", "pistol", "Compact Duty Pistol", "CZ (Česká Zbrojovka)", "P-10 C OR", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.02), Some(7.30), Some(26.0), "Nitride Black", "BP-PISTOL-CZ-P10", false, "Compact striker duty pistol with CHF barrel.", &["compact", "9mm"]),
    pat!("FN-509-TAC", "FN 509 Tactical (9mm)", "pistol", "Tactical Striker Pistol", "FN (Fabrique Nationale)", "509 Tactical", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.50), Some(7.90), Some(27.9), "FDE / Black", "BP-PISTOL-FN-509", false, "Suppressor-ready threaded barrel & optics system.", &["tactical", "9mm", "threaded"]),
    pat!("HK-VP9-OR", "H&K VP9 Optics-Ready (9mm)", "pistol", "Duty Striker Pistol", "Heckler & Koch (H&K)", "VP9 OR", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.09), Some(7.34), Some(25.6), "Hostile Environment Black", "BP-PISTOL-HK-VP9", false, "Ergonomic duty pistol w/ charging supports.", &["duty", "9mm", "le"]),
    pat!("CAN-METE-SFT", "Canik METE SFT Pro (9mm)", "pistol", "Duty Striker Pistol", "Canik", "METE SFT Pro", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(5.00), Some(8.22), Some(28.0), "Tenifer Black", "BP-PISTOL-WALTHER-PDP", false, "Crisp striker trigger & optics-ready duty slide.", &["duty", "9mm"]),
    pat!("SHAD-MR920", "Shadow Systems MR920 Combat (9mm)", "pistol", "Tactical Striker Pistol", "Shadow Systems", "MR920 Combat", Some("9x19mm Parabellum"), "Striker-Fired Semi-Auto", Some(4.00), Some(7.13), Some(21.5), "Nitride Black", "BP-PISTOL-GLOCK", false, "Glock-pattern tactical pistol with multi-footprint optic cut.", &["tactical", "9mm"]),
    pat!("RUG-MK4-2245", "Ruger Mark IV 22/45 Tactical (.22 LR)", "pistol", "Rimfire Training Pistol", "Ruger", "Mark IV 22/45 Tactical", Some(".22 LR"), "Blowback Rimfire", Some(4.40), Some(8.50), Some(33.3), "Satin Black", "BP-PISTOL-RUGER-MK4", false, "One-button takedown academy marksmanship training pistol.", &["training", "22lr", "rimfire"]),

    // --- HAMMER-FIRED PISTOLS (10) ---
    pat!("SPR-1911-OPR", "Springfield 1911 Operator AOS (.45 ACP)", "pistol", "Tactical 1911 Pistol", "Springfield Armory", "1911 Operator AOS", Some(".45 ACP"), "Single-Action Hammer", Some(5.00), Some(8.60), Some(42.0), "Black Cerakote", "BP-PISTOL-1911-GOV", false, "Forged steel rail 1911 w/ optics cut.", &["1911", "45acp", "swat"]),
    pat!("STAC-P-DPO", "Staccato P DPO 2011 (9mm)", "pistol", "SWAT Duty 2011 Pistol", "Staccato", "Staccato P DPO", Some("9x19mm Parabellum"), "Single-Action Hammer 2011", Some(4.40), Some(8.00), Some(33.0), "DLC Black", "BP-PISTOL-2011-DS", false, "Double-stack 2011 SWAT duty sidearm w/ DPO optics.", &["2011", "9mm", "swat", "duty"]),
    pat!("BER-92FS", "Beretta 92FS Service (9mm)", "pistol", "DA/SA Service Pistol", "Beretta", "92FS", Some("9x19mm Parabellum"), "DA/SA Hammer", Some(4.90), Some(8.50), Some(33.3), "Bruniton Black", "BP-PISTOL-BERETTA-92", false, "Classic open-slide DA/SA service pistol.", &["dasa", "9mm", "classic"]),
    pat!("BER-M9A4", "Beretta M9A4 G-Centurion (9mm)", "pistol", "Tactical DA/SA Pistol", "Beretta", "M9A4", Some("9x19mm Parabellum"), "DA/SA Decocker-Only", Some(5.10), Some(8.70), Some(33.4), "FDE Cerakote", "BP-PISTOL-BERETTA-92", false, "Vertec grip, threaded barrel & RDO optics cut.", &["dasa", "9mm", "threaded"]),
    pat!("SIG-P226-LEG", "SIG Sauer P226 Legion RXP (9mm)", "pistol", "DA/SA Duty Pistol", "SIG Sauer", "P226 Legion RXP", Some("9x19mm Parabellum"), "DA/SA Hammer SRT", Some(4.40), Some(7.70), Some(34.0), "Legion Gray Cerakote", "BP-PISTOL-SIG-P226", false, "Classic alloy-frame DA/SA duty pistol w/ SRT.", &["dasa", "9mm", "le"]),
    pat!("SIG-P229-ELT", "SIG Sauer P229 Enhanced Elite (9mm)", "pistol", "Compact DA/SA Pistol", "SIG Sauer", "P229 Enhanced Elite", Some("9x19mm Parabellum"), "DA/SA Hammer SRT", Some(3.90), Some(7.10), Some(32.0), "Nitron Black", "BP-PISTOL-SIG-P226", false, "Compact alloy-frame DA/SA federal/state sidearm.", &["dasa", "9mm", "compact"]),
    pat!("HK-USP-45", "H&K USP45 Tactical (.45 ACP)", "pistol", "Tactical DA/SA Pistol", "Heckler & Koch (H&K)", "USP45 Tactical", Some(".45 ACP"), "DA/SA Hammer", Some(5.09), Some(8.64), Some(32.8), "Hostile Environment Black", "BP-PISTOL-HAMMER", false, "Match trigger, O-ring barrel & recoil reduction system.", &["dasa", "45acp", "tactical"]),
    pat!("CZ-SHAD2-OR", "CZ Shadow 2 Optics-Ready (9mm)", "pistol", "Precision Match Pistol", "CZ (Česká Zbrojovka)", "Shadow 2 OR", Some("9x19mm Parabellum"), "DA/SA Steel Hammer", Some(4.89), Some(8.53), Some(46.5), "Polycoat Black", "BP-PISTOL-CZ-75", false, "All-steel competition & marksmanship instructor pistol.", &["steel", "9mm", "match"]),
    pat!("FN-57-MK3", "FN Five-seveN MK3 MRD (5.7x28mm)", "pistol", "Specialty Duty Pistol", "FN (Fabrique Nationale)", "Five-seveN MK3 MRD", Some("5.7x28mm"), "Delayed Blowback Hammer", Some(4.80), Some(8.20), Some(25.2), "Matte Black", "BP-PISTOL-HAMMER", false, "High-velocity 5.7x28mm optics-ready specialty pistol.", &["5.7x28", "specialty"]),
    pat!("COLT-1911-GOV", "Colt 1911 Classic Government (.45 ACP)", "pistol", "Ceremonial / Duty 1911", "Colt", "1911 Government Series 70", Some(".45 ACP"), "Single-Action Hammer", Some(5.00), Some(8.50), Some(38.0), "Blued Steel", "BP-PISTOL-1911-GOV", false, "Honor guard & historical state issue 1911.", &["1911", "45acp", "honor-guard"]),

    // --- REVOLVERS (6) ---
    pat!("SW-686-4", "Smith & Wesson Model 686 Plus 4\" (.357 Mag)", "revolver", "Duty / Field Revolver", "Smith & Wesson", "Model 686 Plus 4\"", Some(".357 Magnum"), "DA/SA Revolver", Some(4.13), Some(9.56), Some(39.7), "Satin Stainless", "BP-REVOLVER-SW-KLN", false, "L-frame 7-shot stainless conservation/duty revolver.", &["revolver", "357mag", "stainless"]),
    pat!("SW-642-AIR", "Smith & Wesson Model 642 Airweight (.38 Spl +P)", "revolver", "Backup Snub Revolver", "Smith & Wesson", "Model 642 Airweight", Some(".38 Special +P"), "DAO Enclosed Hammer", Some(1.88), Some(6.31), Some(14.4), "Matte Silver Alloy", "BP-REVOLVER-SW-KLN", false, "J-frame concealed backup revolver.", &["revolver", "38spl", "backup"]),
    pat!("RUG-GP100-4", "Ruger GP100 Standard 4.2\" (.357 Mag)", "revolver", "Duty / Conservation Revolver", "Ruger", "GP100 4.2\"", Some(".357 Magnum"), "DA/SA Solid-Frame Revolver", Some(4.20), Some(9.50), Some(40.0), "Satin Stainless", "BP-REVOLVER-RUGER-GP100", false, "Heavy-duty triple-locking cylinder wildlife field revolver.", &["revolver", "357mag", "conservation"]),
    pat!("COLT-PYT-4", "Colt Python 4.25\" (.357 Mag)", "revolver", "Ceremonial / Service Revolver", "Colt", "Python 4.25\"", Some(".357 Magnum"), "DA/SA Revolver", Some(4.25), Some(9.75), Some(42.0), "Polished Stainless", "BP-REVOLVER-DA", false, "Iconic vent-rib ceremonial & legacy patrol revolver.", &["revolver", "357mag", "ceremonial"]),
    pat!("SW-629-6", "Smith & Wesson Model 629 6\" (.44 Mag)", "revolver", "Backcountry Field Revolver", "Smith & Wesson", "Model 629 6\"", Some(".44 Remington Magnum"), "DA/SA Revolver", Some(6.00), Some(11.38), Some(45.2), "Satin Stainless", "BP-REVOLVER-SW-KLN", false, "N-frame heavy backcountry wildlife defense revolver.", &["revolver", "44mag", "wildlife"]),
    pat!("RUG-BLKHWK", "Ruger New Model Blackhawk (.357 Mag)", "revolver", "Single-Action Field Revolver", "Ruger", "New Model Blackhawk", Some(".357 Magnum"), "Single-Action Revolver", Some(4.62), Some(10.50), Some(40.0), "Blued Steel", "BP-REVOLVER-SA", false, "Transfer-bar single-action conservation education revolver.", &["revolver", "single-action"]),

    // --- TACTICAL / PATROL / BATTLE RIFLES (22) ---
    pat!("COLT-M4A1-145", "Colt M4A1 Patrol Carbine 14.5\" (5.56 NATO)", "rifle", "Patrol Carbine", "Colt", "M4A1 LE6920SOCOM", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(14.5), Some(30.5), Some(108.0), "Type III Hardcoat Black", "BP-AR15-DI", false, "Mil-Spec SOCOM profile patrol carbine.", &["patrol", "ar15", "556", "le"]),
    pat!("COLT-LE6920-16", "Colt LE6920 Law Enforcement Carbine 16\" (5.56)", "rifle", "Patrol Carbine", "Colt", "LE6920", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(16.1), Some(32.0), Some(109.0), "Anodized Black", "BP-AR15-DI", false, "Standard state patrol cruiser rifle.", &["patrol", "ar15", "556"]),
    pat!("DD-DDM4V7-16", "Daniel Defense DDM4 V7 LE 16\" (5.56 NATO)", "rifle", "Patrol Carbine", "Daniel Defense", "DDM4 V7 LE", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(16.0), Some(32.25), Some(99.2), "Mil-Spec Black", "BP-AR15-DI", false, "Mid-length CHF barrel & MFR 15.0 M-LOK rail.", &["patrol", "ar15", "556", "le"]),
    pat!("DD-MK18-103", "Daniel Defense MK18 CQB SBR 10.3\" (5.56 NATO)", "rifle", "NFA Short-Barreled Rifle", "Daniel Defense", "MK18 RIS III SBR", Some("5.56x45mm NATO"), "Direct Impingement Select-Fire", Some(10.3), Some(26.75), Some(94.0), "FDE / Black", "BP-AR15-DI", true, "NFA Title II SWAT entry carbine (Form 10).", &["swat", "sbr", "nfa", "556"]),
    pat!("BCM-RECCE-16", "BCM Recce-16 MCMR Patrol Rifle (5.56 NATO)", "rifle", "Patrol Carbine", "BCM (Bravo Company)", "Recce-16 MCMR", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(16.0), Some(32.5), Some(97.6), "Anodized Black", "BP-AR15-DI", false, "ELW barrel, mid-length gas & MCMR-15 handguard.", &["patrol", "ar15", "556"]),
    pat!("BCM-RECCE-145", "BCM Recce-14.5 KMR/MCMR (5.56 NATO)", "rifle", "Patrol Carbine", "BCM (Bravo Company)", "Recce-14.5 MCMR", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(14.5), Some(31.0), Some(95.0), "Anodized Black", "BP-AR15-DI", false, "Pinned & welded 14.5\" patrol carbine.", &["patrol", "ar15", "556"]),
    pat!("LWRC-IC-DI", "LWRC IC-DI Direct Impingement 16.1\" (5.56)", "rifle", "Patrol Carbine", "LWRC International", "IC-DI 16", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(16.1), Some(32.0), Some(105.6), "Anodized Black", "BP-AR15-DI", false, "Full ambi lower & one-piece key BCG.", &["patrol", "ar15", "ambi"]),
    pat!("LWRC-IC-A5", "LWRC IC-A5 Short-Stroke Piston 16.1\" (5.56)", "rifle", "Piston Patrol Rifle", "LWRC International", "IC-A5 16", Some("5.56x45mm NATO"), "Short-Stroke Gas Piston", Some(16.1), Some(32.0), Some(116.8), "Patriot Brown Cerakote", "BP-AR15-PISTON", false, "2-position suppressed/normal piston regulator.", &["piston", "ar15", "556"]),
    pat!("HK-MR556-A1", "H&K MR556A1 / HK416 Piston Rifle (5.56)", "rifle", "SWAT Piston Rifle", "Heckler & Koch (H&K)", "MR556A1", Some("5.56x45mm NATO"), "Short-Stroke Gas Piston", Some(16.5), Some(33.9), Some(138.0), "Matte Black", "BP-AR15-PISTON", false, "German CHF heavy barrel short-stroke piston carbine.", &["piston", "swat", "556"]),
    pat!("LMT-MARSL-16", "LMT MARS-L 16\" Monolithic Patrol Rifle (5.56)", "rifle", "Patrol Carbine", "Lewis Machine & Tool (LMT)", "MARS-L 16\"", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(16.0), Some(32.5), Some(110.0), "Anodized Black", "BP-AR15-DI", false, "MRP monolithic quick-change barrel & full ambi lower.", &["patrol", "ar15", "monolithic"]),
    pat!("LMT-MARSH-308", "LMT MARS-H 7.62 DMR 16\" (.308 Win)", "rifle", "Designated Marksman Rifle", "Lewis Machine & Tool (LMT)", "MARS-H 7.62", Some(".308 Winchester"), "Direct Impingement Semi-Auto", Some(16.0), Some(35.5), Some(148.0), "Anodized Black", "BP-AR10-DI", false, "Monolithic SR-25 DMR precision semi-auto.", &["dmr", "308", "ar10", "swat"]),
    pat!("KAC-SR15-16", "Knight's Armament SR-15 E3 Mod 2 16\" (5.56)", "rifle", "SWAT Carbine", "Knight's Armament (KAC)", "SR-15 E3 Mod 2", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(16.0), Some(33.0), Some(104.8), "Anodized Black", "BP-AR15-DI", false, "E3.2 dual-ejector rounded-lug bolt & URX4 rail.", &["swat", "ar15", "556"]),
    pat!("KAC-SR25-APC", "Knight's Armament SR-25 ACC/APC (.308 Win)", "rifle", "Precision Semi-Auto DMR", "Knight's Armament (KAC)", "SR-25 APC 16\"", Some("7.62x51mm NATO"), "Direct Impingement Semi-Auto", Some(16.0), Some(35.75), Some(134.4), "Anodized Black", "BP-AR10-DI", false, "Precision semi-auto tactical overwatch rifle.", &["dmr", "762nato", "swat"]),
    pat!("FN-FN15-PAT", "FN-15 Patrol Carbine 16\" (5.56 NATO)", "rifle", "Patrol Carbine", "FN (Fabrique Nationale)", "FN-15 Patrol", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(16.0), Some(32.5), Some(106.0), "Anodized Black", "BP-AR15-DI", false, "Mil-Spec LE patrol carbine.", &["patrol", "ar15", "556"]),
    pat!("SPR-SAINT-VIC", "Springfield Saint Victor 16\" (5.56 NATO)", "rifle", "Patrol Carbine", "Springfield Armory", "Saint Victor 16\"", Some("5.56x45mm NATO"), "Direct Impingement Semi-Auto", Some(16.0), Some(32.25), Some(110.4), "Anodized Black", "BP-AR15-DI", false, "Value agency patrol carbine w/ B5 furniture.", &["patrol", "ar15", "556"]),
    pat!("SIG-MCX-SPEAR", "SIG Sauer MCX Spear LT 11.5\" SBR (5.56 NATO)", "rifle", "NFA Piston SBR", "SIG Sauer", "MCX Spear LT 11.5\"", Some("5.56x45mm NATO"), "Short-Stroke Gas Piston", Some(11.5), Some(29.0), Some(104.0), "Coyote Anodized", "BP-RIFLE-SIG-MCX", true, "Bufferless folding-stock SWAT piston SBR.", &["swat", "piston", "sbr", "nfa"]),
    pat!("FN-SCAR-16S", "FN SCAR 16S NRCH 16.25\" (5.56 NATO)", "rifle", "Monolithic Piston Rifle", "FN (Fabrique Nationale)", "SCAR 16S NRCH", Some("5.56x45mm NATO"), "Short-Stroke Gas Piston", Some(16.25), Some(35.25), Some(116.0), "FDE", "BP-RIFLE-FN-SCAR", false, "Non-reciprocating charging handle monolithic piston rifle.", &["piston", "556", "scar"]),
    pat!("FN-SCAR-17S", "FN SCAR 17S NRCH 16.25\" (7.62 NATO)", "rifle", "Battle Rifle / DMR", "FN (Fabrique Nationale)", "SCAR 17S NRCH", Some("7.62x51mm NATO"), "Short-Stroke Gas Piston", Some(16.25), Some(36.0), Some(128.0), "FDE", "BP-RIFLE-FN-SCAR", false, "Lightweight 7.62 NATO tactical battle rifle.", &["dmr", "762nato", "scar"]),
    pat!("ZAS-ZPAP-M70", "Zastava ZPAP M70 AKM (7.62x39mm)", "rifle", "OPFOR / Familiarization Rifle", "Zastava", "ZPAP M70", Some("7.62x39mm"), "Long-Stroke Gas Piston", Some(16.3), Some(35.0), Some(126.4), "Blued / Walnut", "BP-RIFLE-AK-PATTERN", false, "Academy familiarization & bulged-trunnion AKM.", &["ak", "762x39", "training"]),
    pat!("IWI-TAVOR-X95", "IWI Tavor X95 Bullpup 16.5\" (5.56 NATO)", "rifle", "Compact Bullpup Rifle", "IWI (Israel Weapon Industries)", "Tavor X95", Some("5.56x45mm NATO"), "Long-Stroke Piston Bullpup", Some(16.5), Some(26.12), Some(126.4), "OD Green", "BP-RIFLE-TAVOR-X95", false, "Compact vehicle/entry non-NFA bullpup rifle.", &["bullpup", "556", "compact"]),
    pat!("SPR-M1A-SCT", "Springfield M1A Scout Squad 18\" (.308 Win)", "rifle", "Battle Rifle", "Springfield Armory", "M1A Scout Squad", Some(".308 Winchester"), "Short-Stroke Gas Op-Rod", Some(18.0), Some(40.33), Some(140.8), "Parkerized / Composite", "BP-RIFLE-M1A-M14", false, "Classic 7.62 battle rifle w/ forward scout rail.", &["m1a", "308", "battle-rifle"]),
    pat!("RUG-MINI14-TAC", "Ruger Mini-14 Tactical 16.1\" (5.56 NATO)", "rifle", "Correctional / Perimeter Rifle", "Ruger", "Mini-14 Tactical", Some("5.56x45mm NATO"), "Garand-Style Gas Op-Rod", Some(16.12), Some(36.75), Some(107.2), "Matte Black / Synthetic", "BP-RIFLE-MINI14", false, "Training perimeter tower & transport rifle.", &["modoc", "556", "perimeter"]),

    // --- PRECISION BOLT, RIMFIRE, LEVER & MUZZLELOADER RIFLES (18) ---
    pat!("REM-700-POL", "Remington 700 Police Precision 24\" (.308 Win)", "rifle", "SWAT Precision Bolt Rifle", "Remington", "700 Police", Some(".308 Winchester"), "Bolt-Action", Some(24.0), Some(43.75), Some(144.0), "Parkerized / HS Precision", "BP-RIFLE-BOLT", false, "Heavy-contour law enforcement precision rifle.", &["precision", "bolt", "308", "swat"]),
    pat!("REM-700-SPS", "Remington 700 SPS Tactical 20\" (.308 Win)", "rifle", "Tactical Bolt Rifle", "Remington", "700 SPS Tactical", Some(".308 Winchester"), "Bolt-Action", Some(20.0), Some(39.6), Some(120.0), "Matte Blued", "BP-RIFLE-BOLT", false, "Compact 20\" threaded-muzzle sniper rifle.", &["precision", "bolt", "308"]),
    pat!("TIK-T3X-TACA1", "Tikka T3x TAC A1 24\" (6.5 Creedmoor)", "rifle", "SWAT Chassis Precision Rifle", "Tikka", "T3x TAC A1", Some("6.5mm Creedmoor"), "Bolt-Action", Some(24.0), Some(43.5), Some(177.6), "Matte Black Chassis", "BP-RIFLE-TIKKA-T3X", false, "Folding chassis precision long-range sniper platform.", &["precision", "6.5cm", "chassis", "swat"]),
    pat!("TIK-T3X-LITE", "Tikka T3x Lite 22.4\" (.270 Win)", "rifle", "Conservation / Sporting Rifle", "Tikka", "T3x Lite", Some(".270 Winchester"), "Bolt-Action", Some(22.4), Some(42.6), Some(102.4), "Stainless / Synthetic", "BP-RIFLE-TIKKA-T3X", false, "Lightweight wildlife management bolt rifle.", &["sporting", "bolt", "conservation"]),
    pat!("SAV-110-TAC", "Savage 110 Tactical Desert 24\" (6.5 CM)", "rifle", "Precision Bolt Rifle", "Savage Arms", "110 Tactical Desert", Some("6.5mm Creedmoor"), "Bolt-Action AccuTrigger", Some(24.0), Some(46.5), Some(141.9), "FDE / Matte Black", "BP-RIFLE-SAVAGE-110", false, "AccuFit stock & threaded heavy barrel.", &["precision", "6.5cm", "bolt"]),
    pat!("RUG-RPR-65", "Ruger Precision Rifle Gen 3 24\" (6.5 CM)", "rifle", "Chassis Precision Rifle", "Ruger", "Precision Rifle 6.5 CM", Some("6.5mm Creedmoor"), "Bolt-Action Chassis", Some(24.0), Some(43.25), Some(171.2), "Anodized Black", "BP-RIFLE-BOLT", false, "Academy long-range marksman training rifle.", &["precision", "6.5cm", "chassis"]),
    pat!("BERG-B14-HMR", "Bergara B-14 HMR 22\" (6.5 Creedmoor)", "rifle", "Precision Bolt Rifle", "Bergara", "B-14 HMR", Some("6.5mm Creedmoor"), "Bolt-Action (Rem 700 Footprint)", Some(22.0), Some(41.5), Some(147.2), "Matte Blued / Mini-Chassis", "BP-RIFLE-BOLT", false, "Rem 700 footprint precision marksman rifle.", &["precision", "6.5cm", "bolt"]),
    pat!("BRN-XBOLT-308", "Browning X-Bolt Hunter (.308 Win)", "rifle", "Sporting Bolt Rifle", "Browning", "X-Bolt Hunter", Some(".308 Winchester"), "60-Deg Bolt-Action", Some(22.0), Some(42.0), Some(107.0), "Satin Walnut / Matte Blued", "BP-RIFLE-BOLT", false, "Conservation sporting & range demo rifle.", &["sporting", "308", "bolt"]),
    pat!("MAU-M98-STD", "Mauser M98 Standard (.30-06 Springfield)", "rifle", "CRF Sporting Bolt Rifle", "Mauser", "M98 Standard", Some(".30-06 Springfield"), "Controlled-Round Feed Bolt", Some(24.0), Some(44.5), Some(128.0), "Blued / Walnut", "BP-RIFLE-MAUSER-98", false, "Classic controlled-round feed sporting action.", &["crf", "30-06", "mauser"]),
    pat!("CMP-M1-GARAND", "USGI M1 Garand (.30-06 Springfield)", "rifle", "Ceremonial / Honor Guard Rifle", "Springfield Armory (USGI)", "M1 Garand", Some(".30-06 Springfield"), "Gas-Operated En-Bloc", Some(24.0), Some(43.5), Some(152.0), "Parkerized / Walnut", "BP-RIFLE-M1-GARAND", false, "Honor guard & ceremonial salute rifle.", &["honor-guard", "30-06", "ceremonial"]),
    pat!("RUG-1022-CARB", "Ruger 10/22 Carbine 18.5\" (.22 LR)", "rifle", "Hunter-Ed Training Rifle", "Ruger", "10/22 Carbine", Some(".22 LR"), "Blowback Rimfire", Some(18.5), Some(37.0), Some(80.0), "Satin Black / Birch", "BP-RIFLE-RIMFIRE", false, "CONSV Hunter Education fleet rimfire rifle.", &["mdc", "22lr", "training"]),
    pat!("RUG-1022-TD", "Ruger 10/22 Takedown 16.4\" (.22 LR)", "rifle", "Packable Rimfire Rifle", "Ruger", "10/22 Takedown", Some(".22 LR"), "Blowback Rimfire", Some(16.4), Some(35.0), Some(74.0), "Stainless / Synthetic", "BP-RIFLE-RIMFIRE", false, "Quick-detach takedown conservation training rifle.", &["mdc", "22lr", "takedown"]),
    pat!("CZ-457-VARM", "CZ 457 Varmint Precision (.22 LR)", "rifle", "Precision Rimfire Trainer", "CZ (Česká Zbrojovka)", "457 Varmint", Some(".22 LR"), "Bolt-Action Rimfire", Some(20.5), Some(38.1), Some(112.0), "Blued / Turkish Walnut", "BP-RIFLE-RIMFIRE-BOLT", false, "Low-cost precision sniper marksmanship trainer.", &["22lr", "precision", "trainer"]),
    pat!("SAV-MK2-FVT", "Savage Mark II FVT Peep Sight (.22 LR)", "rifle", "Youth / Hunter-Ed Bolt Rifle", "Savage Arms", "Mark II FVT", Some(".22 LR"), "Bolt-Action Rimfire", Some(21.0), Some(39.75), Some(96.0), "Matte Blued / Synthetic", "BP-RIFLE-RIMFIRE-BOLT", false, "Williams peep sight CONSV youth marksmanship rifle.", &["mdc", "22lr", "youth"]),
    pat!("RUG-AMR-RF", "Ruger American Rimfire 18\" (.22 LR)", "rifle", "Training Bolt Rifle", "Ruger", "American Rimfire", Some(".22 LR"), "Bolt-Action Rimfire", Some(18.0), Some(37.0), Some(96.0), "Matte Black / Synthetic", "BP-RIFLE-RIMFIRE-BOLT", false, "Uses standard 10/22 rotary magazines.", &["22lr", "bolt", "training"]),
    pat!("MAR-1895-SBL", "Marlin 1895 SBL Guide Gun (.45-70 Govt)", "rifle", "Backcountry Lever-Action", "Marlin", "1895 SBL", Some(".45-70 Government"), "Lever-Action", Some(19.1), Some(37.25), Some(116.8), "Polished Stainless / Laminate", "BP-RIFLE-LEVER", false, "Heavy wildlife defense lever rifle w/ ghost ring.", &["lever", "45-70", "wildlife"]),
    pat!("HEN-BIGBOY-357", "Henry Big Boy X Model (.357 Mag)", "rifle", "Lever-Action Utility Rifle", "Henry Repeating Arms", "Big Boy X Model", Some(".357 Magnum"), "Lever-Action Side Gate", Some(17.4), Some(36.3), Some(116.8), "Blued / Black Synthetic", "BP-RIFLE-LEVER", false, "Threaded-muzzle conservation & range demo lever rifle.", &["lever", "357mag"]),
    pat!("CVA-ACCURA-MRX", "CVA Accura MR-X Inline (.50 Cal BP)", "rifle", "Hunter-Ed Muzzleloader", "CVA (Connecticut Valley Arms)", "Accura MR-X", Some(".50 Cal Muzzleloader"), "Break-Action Inline BP", Some(26.0), Some(41.0), Some(102.4), "Cerakote / Camo", "BP-RIFLE-MUZZLELOADER", false, "CONSV alternative-methods hunter education muzzleloader.", &["mdc", "muzzleloader", "50cal"]),

    // --- SHOTGUNS (11) ---
    pat!("REM-870-POL", "Remington 870 Police Magnum 18\" (12 Ga)", "shotgun", "Patrol Pump Shotgun", "Remington", "870 Police Magnum", Some("12 Gauge (3\")"), "Pump-Action", Some(18.0), Some(38.5), Some(116.0), "Parkerized", "BP-SHOTGUN-PUMP", false, "All-steel receiver & milled extractor LE patrol shotgun.", &["patrol", "12ga", "pump", "le"]),
    pat!("REM-870-WNG", "Remington 870 Wingmaster 28\" (12 Ga)", "shotgun", "Conservation Sporting Shotgun", "Remington", "870 Wingmaster", Some("12 Gauge (3\")"), "Pump-Action", Some(28.0), Some(48.5), Some(120.0), "High-Gloss Blued / Walnut", "BP-SHOTGUN-PUMP", false, "CONSV wingshooting & hunter safety shotgun.", &["mdc", "12ga", "sporting"]),
    pat!("MOSS-500-FLD", "Mossberg 500 Field 20 Gauge (20 Ga)", "shotgun", "Youth Hunter-Ed Shotgun", "Mossberg", "500 Bantam Field", Some("20 Gauge (3\")"), "Pump-Action", Some(22.0), Some(41.75), Some(104.0), "Blued / Wood", "BP-SHOTGUN-MOSSBERG-590", false, "CONSV youth hunter education 20 gauge shotgun.", &["mdc", "20ga", "youth"]),
    pat!("MOSS-590A1-20", "Mossberg 590A1 Tactical 20\" (12 Ga)", "shotgun", "Duty / Less-Lethal Shotgun", "Mossberg", "590A1 Heavy-Walled", Some("12 Gauge (3\")"), "Pump-Action", Some(20.0), Some(41.0), Some(118.0), "Parkerized", "BP-SHOTGUN-MOSSBERG-590", false, "Mil-Spec heavy-walled barrel & steel trigger guard.", &["duty", "12ga", "less-lethal"]),
    pat!("MOSS-590-SHK", "Mossberg 590 Breacher / Compact 14\" (12 Ga)", "shotgun", "SWAT Breaching Shotgun", "Mossberg", "590A1 Compact Breacher", Some("12 Gauge (3\")"), "Pump-Action", Some(14.0), Some(33.5), Some(96.0), "Parkerized", "BP-SHOTGUN-MOSSBERG-590", true, "NFA SBS tactical lock-breaching shotgun (Form 10).", &["swat", "sbs", "nfa", "breacher"]),
    pat!("MOSS-940-PRO", "Mossberg 940 Pro Tactical 18.5\" (12 Ga)", "shotgun", "Semi-Auto Tactical Shotgun", "Mossberg", "940 Pro Tactical", Some("12 Gauge (3\")"), "Gas Semi-Auto", Some(18.5), Some(37.5), Some(120.0), "Matte Blued", "BP-SHOTGUN-SEMI", false, "Optic-ready tactical semi-auto shotgun.", &["tactical", "12ga", "semi-auto"]),
    pat!("BEN-M4-TAC", "Benelli M4 Tactical Entry 18.5\" (12 Ga)", "shotgun", "SWAT Semi-Auto Shotgun", "Benelli", "M4 Tactical", Some("12 Gauge (3\")"), "Dual-ARGO Gas Semi-Auto", Some(18.5), Some(40.0), Some(134.0), "Matte Black", "BP-SHOTGUN-SEMI", false, "USMC M1014 pattern dual-ARGO tactical shotgun.", &["swat", "12ga", "argo"]),
    pat!("BEN-M2-TAC", "Benelli M2 Tactical 18.5\" (12 Ga)", "shotgun", "Inertia Tactical Shotgun", "Benelli", "M2 Tactical", Some("12 Gauge (3\")"), "Inertia-Driven Semi-Auto", Some(18.5), Some(39.75), Some(107.2), "Matte Black", "BP-SHOTGUN-INERTIA", false, "Lightweight gas-free inertia patrol shotgun.", &["patrol", "12ga", "inertia"]),
    pat!("BEN-SBE3-28", "Benelli Super Black Eagle 3 (12 Ga 3.5\")", "shotgun", "Conservation Waterfowl Shotgun", "Benelli", "Super Black Eagle 3", Some("12 Gauge (3.5\")"), "Inertia-Driven Semi-Auto", Some(28.0), Some(49.6), Some(112.0), "Optifade Camo", "BP-SHOTGUN-INERTIA", false, "CONSV waterfowl clinic & wildlife sampling shotgun.", &["mdc", "12ga", "inertia"]),
    pat!("BER-1301-TAC", "Beretta 1301 Tactical Mod 2 18.5\" (12 Ga)", "shotgun", "Patrol Semi-Auto Shotgun", "Beretta", "1301 Tactical Mod 2", Some("12 Gauge (3\")"), "B-Link Gas Semi-Auto", Some(18.5), Some(37.8), Some(107.2), "Matte Black", "BP-SHOTGUN-BERETTA-1301", false, "Ultra-fast B-Link cycling patrol tactical shotgun.", &["patrol", "12ga", "1301"]),
    pat!("BRN-CIT-725", "Browning Citori 725 Sporting 30\" (12 Ga)", "shotgun", "Over/Under Clay Shotgun", "Browning", "Citori 725 Sporting", Some("12 Gauge (3\")"), "Over/Under Boxlock", Some(30.0), Some(48.0), Some(126.0), "Silver Nitride / Walnut", "BP-SHOTGUN-OVERUNDER", false, "CONSV trap/skeet range instructor over/under.", &["mdc", "12ga", "over-under"]),

    // --- SMG / PCC & LESS-LETHAL LAUNCHERS / CEWS (11) ---
    pat!("HK-MP5A3", "H&K MP5A3 Collapsible Stock (9mm)", "smg_pcc", "NFA Submachine Gun", "Heckler & Koch (H&K)", "MP5A3", Some("9x19mm Parabellum"), "Roller-Delayed Select-Fire", Some(8.85), Some(26.8), Some(109.0), "Matte Black", "BP-PCC-SMG", true, "NFA Title II roller-delayed tactical SMG (Form 10).", &["swat", "smg", "nfa", "9mm"]),
    pat!("HK-MP5SD", "H&K MP5SD Integrally Suppressed (9mm)", "smg_pcc", "NFA Integrally Suppressed SMG", "Heckler & Koch (H&K)", "MP5SD", Some("9x19mm Parabellum"), "Roller-Delayed Select-Fire", Some(5.75), Some(30.7), Some(120.0), "Matte Black", "BP-PCC-SMG", true, "Dual NFA stamp/Form 10 ported-barrel suppressed SMG.", &["swat", "smg", "nfa", "suppressed"]),
    pat!("SIG-MPX-K", "SIG Sauer MPX-K 4.5\" SBR (9mm)", "smg_pcc", "NFA Piston PCC/SMG", "SIG Sauer", "MPX-K SBR", Some("9x19mm Parabellum"), "Short-Stroke Gas Piston", Some(4.50), Some(22.25), Some(80.0), "Anodized Black", "BP-PCC-SIG-MPX", true, "Ultra-compact dignitary protection & SWAT entry PCC.", &["swat", "pcc", "nfa", "9mm"]),
    pat!("BT-APC9-PRO", "B&T APC9 Pro 6.9\" (9mm)", "smg_pcc", "NFA Tactical PCC/SMG", "B&T (Brügger & Thomet)", "APC9 Pro", Some("9x19mm Parabellum"), "Hydraulic-Buffered Blowback", Some(6.90), Some(23.5), Some(88.0), "Anodized Black", "BP-PCC-BT-APC9", true, "US Army SCW-pattern hydraulic-buffered subgun.", &["swat", "pcc", "nfa", "9mm"]),
    pat!("CZ-SCORP-3", "CZ Scorpion 3+ Carbine 16\" (9mm)", "smg_pcc", "Direct-Blowback PCC", "CZ (Česká Zbrojovka)", "Scorpion 3+ Carbine", Some("9x19mm Parabellum"), "Direct Blowback", Some(16.3), Some(34.25), Some(110.4), "Matte Black", "BP-PCC-BLOWBACK", false, "Non-NFA patrol & training 9mm PCC.", &["pcc", "9mm", "blowback"]),
    pat!("DEF-1425-40", "Defense Technology 1425 40mm LMT Launcher", "launcher", "40mm Less-Lethal Launcher", "Defense Technology (Safariland)", "1425 Tactical 40mm", Some("40mm Low-Velocity (40x46mm)"), "Single-Shot Break-Action DAO", Some(14.0), Some(28.5), Some(92.0), "Matte Black", "BP-LAUNCHER-LL", false, "Standard LE 40mm sponge & OC barricade launcher.", &["less-lethal", "40mm", "patrol"]),
    pat!("DEF-1325-40", "Defense Technology 1325 40mm Compact", "launcher", "40mm Less-Lethal Launcher", "Defense Technology (Safariland)", "1325 40mm", Some("40mm Low-Velocity (40x46mm)"), "Single-Shot Break-Action DAO", Some(10.0), Some(24.5), Some(82.0), "Matte Black", "BP-LAUNCHER-LL", false, "Compact entry team 40mm launcher.", &["less-lethal", "40mm"]),
    pat!("PENN-GL6-40", "Penn Arms GL-6 40mm Multi-Launcher", "launcher", "40mm 6-Shot Rotary Launcher", "Penn Arms", "GL-6 40mm", Some("40mm Low-Velocity (40x46mm)"), "6-Shot Revolving DAO", Some(12.0), Some(31.5), Some(152.0), "Matte Black", "BP-LAUNCHER-LL", false, "6-round crowd control & correctional riot launcher.", &["less-lethal", "40mm", "modoc"]),
    pat!("PBL-VKS-PRO", "PepperBall VKS Pro HPA Launcher (.68 Cal)", "launcher", "HPA Less-Lethal Launcher", "PepperBall", "VKS Pro", Some(".68 Cal PepperBall"), "Dual-Feed HPA Pneumatic", Some(10.0), Some(30.5), Some(104.0), "Black / Yellow", "BP-LL-PEPPERBALL", false, "Correctional CERT & crowd control PAVA launcher.", &["less-lethal", "pepperball", "modoc"]),
    pat!("PBL-FTC-PRO", "PepperBall FTC Hopper Launcher (.68 Cal)", "launcher", "HPA Less-Lethal Launcher", "PepperBall", "FTC", Some(".68 Cal PepperBall"), "Hopper-Fed HPA Pneumatic", Some(10.5), Some(29.0), Some(96.0), "Black / Yellow", "BP-LL-PEPPERBALL", false, "High-capacity 160-ball hopper crowd management launcher.", &["less-lethal", "pepperball"]),
    pat!("AXON-TASER-7", "Axon TASER 7 Dual-Bay CEW", "launcher", "Conducted Energy Weapon", "Axon (TASER)", "TASER 7", None, "Dual-Bay Conducted Energy", None, Some(7.80), Some(11.4), "High-Vis Yellow / Black", "BP-LL-CEW-TASER", false, "Standard patrol dual-cartridge CEW w/ dock sync.", &["cew", "taser", "less-lethal", "patrol"]),
    pat!("AXON-TASER-10", "Axon TASER 10 10-Probe CEW", "launcher", "Conducted Energy Weapon", "Axon (TASER)", "TASER 10", None, "10-Bay Individual Probe CEW", None, Some(7.90), Some(12.6), "High-Vis Yellow / Black", "BP-LL-CEW-TASER", false, "Next-gen 45-ft range 10-probe duty CEW.", &["cew", "taser", "less-lethal"]),

    // --- CROSSBOWS & ARCHERY (7) ---
    pat!("RAV-R29X", "Ravin R29X Sniper Compound Crossbow", "crossbow", "Compound Crossbow", "Ravin Crossbows", "R29X Sniper", Some("Ravin R-Series Clip-On Bolt"), "HeliCoil Compound Crossbow", None, Some(29.0), Some(108.0), "Predator Dusk Camo", "BP-CROSSBOW", false, "450 FPS compact wildlife & archery demonstration crossbow.", &["mdc", "crossbow", "compound"]),
    pat!("RAV-R500", "Ravin R500 Electric-Drive Crossbow", "crossbow", "Compound Crossbow", "Ravin Crossbows", "R500", Some("Ravin R-Series Clip-On Bolt"), "HexCoil 500 FPS Crossbow", None, Some(28.0), Some(134.4), "Slate Gray", "BP-CROSSBOW", false, "High-speed precision crossbow w/ VersaDrive.", &["mdc", "crossbow"]),
    pat!("TP-NITRO-505", "TenPoint Nitro 505 ACUslide Crossbow", "crossbow", "Compound Crossbow", "TenPoint Crossbow Technologies", "Nitro 505", Some("Micro-Diameter Crossbow Bolt"), "Reverse-Draw Compound", None, Some(30.5), Some(126.4), "Veil Alpine Camo", "BP-CROSSBOW", false, "Safe silent de-cocking ACUslide conservation unit.", &["mdc", "crossbow"]),
    pat!("TP-FLAT-460", "TenPoint Flatline 460 Compact Crossbow", "crossbow", "Compound Crossbow", "TenPoint Crossbow Technologies", "Flatline 460", Some("16\" Crossbow Bolt"), "Compact Compound Crossbow", None, Some(26.5), Some(120.0), "Graphite / Camo", "BP-CROSSBOW", false, "Ultra-compact field crossbow.", &["crossbow"]),
    pat!("EXC-ASSN-400", "Excalibur Assassin 400 TD Recurve Crossbow", "crossbow", "Recurve Crossbow", "Excalibur Crossbow", "Assassin 400 TD", Some("18\" Crossbow Bolt"), "Takedown Recurve Crossbow", None, Some(32.0), Some(126.4), "TrueTimber Strata", "BP-CROSSBOW-RECURVE", false, "Camless recurve takedown crossbow w/ Charger crank.", &["mdc", "crossbow", "recurve"]),
    pat!("BARN-HYP-RAP", "Barnett Hyper Raptor Crossbow", "crossbow", "Compound Crossbow", "Barnett", "Hyper Raptor", Some("20\" Crossbow Bolt"), "Compound Crossbow", None, Some(32.5), Some(113.6), "Mossy Oak", "BP-CROSSBOW", false, "Hunter education youth & adult demo crossbow.", &["mdc", "crossbow"]),
    pat!("MAT-PHASE4", "Mathews Phase 4 29\" Compound Bow", "crossbow", "Archery Compound Bow", "Mathews", "Phase 4 29", Some("22\" Crossbow Bolt"), "SwitchWeight Compound Bow", None, Some(29.0), Some(71.7), "Green Ambush", "BP-BOW-COMPOUND", false, "CONSV archery education & NASP demonstration bow.", &["mdc", "archery", "bow"]),

    // --- TACTICAL & FIELD KNIVES (10) ---
    pat!("BM-140BK-NIM", "Benchmade 140BK Nimravus Fixed Blade", "knife", "Fixed-Blade Field Knife", "Benchmade", "140BK Nimravus", None, "Fixed Blade (154CM)", Some(4.50), Some(9.45), Some(6.2), "BK1 Black / Aluminum", "BP-KNIFE-FIXED", false, "Conservation & tactical rescue fixed blade.", &["knife", "fixed", "rescue"]),
    pat!("BM-375-ADMS", "Benchmade 375 Fixed Adamas (CPM-CruWear)", "knife", "Heavy Tactical Fixed Knife", "Benchmade", "375FE-1 Fixed Adamas", None, "Fixed Blade (CPM-CruWear)", Some(4.20), Some(9.03), Some(5.7), "Flat Earth Cerakote", "BP-KNIFE-FIXED", false, "Heavy-duty SWAT pry/utility fixed blade.", &["knife", "fixed", "swat"]),
    pat!("BM-551-GRIP", "Benchmade 551 Griptilian Folder (S30V)", "knife", "Field Folding Knife", "Benchmade", "551 Griptilian", None, "AXIS Lock Folder", Some(3.45), Some(8.07), Some(3.8), "Satin / Black Noryl", "BP-KNIFE-FOLDER", false, "Standard agency field folding knife.", &["knife", "folder", "axis"]),
    pat!("BM-3300-INF", "Benchmade 3300 Infidel OTF Automatic", "knife", "OTF Automatic Knife", "Benchmade", "3300BK Infidel", None, "Dual-Action OTF Auto (D2)", Some(3.91), Some(8.91), Some(4.9), "Black Anodized", "BP-KNIFE-OTF", false, "LE/SWAT double-edge out-the-front automatic knife.", &["knife", "otf", "auto", "le"]),
    pat!("BM-176-SOCP", "Benchmade 176BK SOCP Dagger", "knife", "Retention / CQB Knife", "Benchmade", "176BK SOCP Dagger", None, "Skeletonized Fixed (440C)", Some(3.22), Some(7.25), Some(2.1), "Black Coated", "BP-KNIFE-FIXED", false, "MOLLE vest-mounted weapon-retention CQB dagger.", &["knife", "fixed", "swat"]),
    pat!("SPY-PM2-S45", "Spyderco Paramilitary 2 (CPM-S45VN)", "knife", "Tactical Folding Knife", "Spyderco", "Paramilitary 2", None, "Compression Lock Folder", Some(3.44), Some(8.29), Some(3.8), "DLC Black / G10", "BP-KNIFE-FOLDER", false, "Patrol utility & seat-belt rescue folder.", &["knife", "folder"]),
    pat!("TOPS-BOB-FC", "TOPS B.O.B. Fieldcraft Survival Knife", "knife", "Bushcraft / Field Fixed Knife", "TOPS Knives", "B.O.B. Fieldcraft", None, "Fixed Blade (1095 Carbon)", Some(4.75), Some(10.0), Some(9.6), "Tumble Finish / Micarta", "BP-KNIFE-FIXED", false, "CONSV backcountry survival & forestry field knife.", &["knife", "fixed", "mdc"]),
    pat!("ESEE-5-BLK", "ESEE-5 SERE Survival Knife (1095)", "knife", "Heavy Survival Fixed Knife", "ESEE Knives", "ESEE-5P", None, "0.25\" Full-Tang Fixed", Some(5.25), Some(11.0), Some(16.0), "Black Powder Coat / G10", "BP-KNIFE-FIXED", false, "Heavy rescue & SERE extraction knife w/ glass breaker.", &["knife", "fixed", "rescue"]),
    pat!("KBR-1217-USMC", "KA-BAR Full-Size USMC Fighting/Utility Knife", "knife", "Utility Fixed Knife", "KA-BAR", "1217 USMC", None, "Fixed Blade (1095 Cro-Van)", Some(7.00), Some(11.88), Some(11.2), "Black Powder / Stacked Leather", "BP-KNIFE-FIXED", false, "Classic utility & ceremonial field knife.", &["knife", "fixed"]),
    pat!("MT-ULTRATECH", "Microtech Ultratech T/E OTF Automatic", "knife", "OTF Automatic Knife", "Microtech", "Ultratech T/E", None, "Dual-Action OTF Auto (M390)", Some(3.35), Some(8.36), Some(3.5), "Black Anodized", "BP-KNIFE-OTF", false, "Tactical Tanto OTF duty automatic knife.", &["knife", "otf", "auto"]),

    // --- OPTICS, LPVO, THERMAL/NVG & WEAPON LIGHTS/LASERS (16) ---
    pat!("AIM-COMPM5S", "Aimpoint CompM5s 2 MOA Red Dot", "optic", "Duty Red Dot Sight", "Aimpoint", "CompM5s w/ LRP Mount", None, "2 MOA Red Dot (AAA)", None, Some(3.30), Some(8.3), "Hard Anodized Black", "BP-OPTIC", false, "50,000-hr battery duty patrol carbine red dot.", &["optic", "red-dot", "patrol"]),
    pat!("AIM-ACRO-P2", "Aimpoint ACRO P-2 Enclosed Pistol Optic", "optic", "Enclosed Pistol Red Dot", "Aimpoint", "ACRO P-2", None, "3.5 MOA Enclosed Emitter (CR2032)", None, Some(1.90), Some(2.1), "Hard Anodized Black", "BP-OPTIC", false, "Fully enclosed duty handgun optic for Glock MOS.", &["optic", "pistol-dot", "le"]),
    pat!("AIM-PRO", "Aimpoint PRO Patrol Rifle Optic", "optic", "Patrol Red Dot Sight", "Aimpoint", "PRO (Patrol Rifle Optic)", None, "2 MOA Red Dot (1/3N)", None, Some(4.50), Some(11.6), "Matte Black", "BP-OPTIC", false, "Standard state patrol cruiser rifle optic.", &["optic", "red-dot", "patrol"]),
    pat!("TRJ-ACOG-TA31", "Trijicon ACOG 4x32 TA31F Prism Scope", "optic", "Fixed Magnified Prism", "Trijicon", "ACOG 4x32 TA31F", None, "Fiber/Tritium 4x32 BDC", None, Some(5.80), Some(15.1), "Matte Black", "BP-OPTIC", false, "Battery-free dual-illuminated 5.56 BDC combat optic.", &["optic", "prism", "acog"]),
    pat!("TRJ-RMR-HD", "Trijicon RMR HD Pistol Red Dot", "optic", "Duty Pistol Red Dot", "Trijicon", "RMR HD 3.25 MOA", None, "Forward-Sensor Red Dot (CR2032)", None, Some(2.15), Some(1.7), "Forged Aluminum Black", "BP-OPTIC", false, "Auto-brightness forward light sensor duty handgun dot.", &["optic", "pistol-dot", "rmr"]),
    pat!("TRJ-VCOG-18", "Trijicon VCOG 1-8x28 FFP LPVO", "optic", "LPVO Tactical Scope", "Trijicon", "VCOG 1-8x28 SCO", None, "FFP 1-8x Illuminated (AA)", None, Some(10.8), Some(31.5), "Matte Black", "BP-OPTIC-LPVO", false, "USMC SCO ruggedized forged-housing 1-8x LPVO.", &["optic", "lpvo", "swat"]),
    pat!("EOT-EXPS3-0", "EOTech EXPS3-0 Holographic NVG Sight", "optic", "Holographic Weapon Sight", "EOTech", "EXPS3-0", None, "68 MOA Ring / 1 MOA Dot (CR123A)", None, Some(3.80), Some(11.2), "Matte Black", "BP-OPTIC", false, "NVG-compatible QD holographic CQB optic.", &["optic", "holographic", "nvg"]),
    pat!("VTX-RZR-110", "Vortex Razor HD Gen III 1-10x24 FFP", "optic", "LPVO Precision Scope", "Vortex Optics", "Razor HD Gen III 1-10x24", None, "FFP 1-10x MRAD (CR2032)", None, Some(10.1), Some(21.5), "Stealth Shadow Bronze", "BP-OPTIC-LPVO", false, "34mm tube daylight-bright patrol/DMR LPVO.", &["optic", "lpvo", "dmr"]),
    pat!("NF-ATACR-416", "Nightforce ATACR 4-16x42 F1 Precision Scope", "optic", "SWAT Precision Rifle Scope", "Nightforce", "ATACR 4-16x42 F1 Mil-XT", None, "FFP 4-16x ZeroHold (CR2032)", None, Some(12.6), Some(30.0), "Matte Black", "BP-OPTIC-LPVO", false, "34mm tube precision sniper & DMR scope.", &["optic", "precision", "swat"]),
    pat!("LEU-MK5-318", "Leupold Mark 5HD 3.6-18x44 M5C3 FFP", "optic", "Precision Rifle Scope", "Leupold", "Mark 5HD 3.6-18x44", None, "FFP 3.6-18x PR1-MIL", None, Some(12.06), Some(26.0), "Matte Black", "BP-OPTIC-LPVO", false, "35mm tube lightweight precision bolt rifle scope.", &["optic", "precision"]),
    pat!("PUL-THM2-XP50", "Pulsar Thermion 2 LRF XP50 Pro Thermal", "optic", "Thermal Weapon Scope", "Pulsar (Thermal)", "Thermion 2 LRF XP50 Pro", None, "640x480 Thermal w/ LRF", None, Some(16.5), Some(34.2), "Matte Black", "BP-OPTIC-THERMAL-NVG", false, "CONSV feral hog management & SWAT thermal surveillance scope.", &["thermal", "mdc", "swat"]),
    pat!("L3-PVS14-WP", "L3Harris PVS-14 Gen3 White Phosphor NVG", "optic", "Night Vision Monocular", "L3Harris", "AN/PVS-14 Gen3 WP", None, "Gen3 Unfilmed WP IIT (AA)", None, Some(4.50), Some(12.4), "Matte Black", "BP-OPTIC-THERMAL-NVG", false, "Helmet/weapon-mountable tactical night vision monocular.", &["nvg", "itar", "swat"]),
    pat!("L3-PEQ15-ATPIAL", "L3Harris AN/PEQ-15 ATPIAL IR/Vis Laser", "optic", "IR Aiming Laser / Illuminator", "L3Harris", "AN/PEQ-15 ATPIAL", None, "Class 3B IR Laser + Vis (CR123A)", None, Some(4.60), Some(7.5), "FDE", "BP-LIGHT-IR-LASER", false, "Restricted LE/Military IR aiming laser & illuminator.", &["ir-laser", "nvg", "swat"]),
    pat!("SF-X300U-B", "SureFire X300U-B Ultra 1000-Lumen Pistol Light", "optic", "Duty Pistol Light", "SureFire", "X300U-B", None, "1000 lm LED (2x CR123A)", None, Some(3.76), Some(4.1), "Hard Anodized Black", "BP-LIGHT-IR-LASER", false, "Thumbscrew rail duty handgun weapon light.", &["light", "pistol", "patrol"]),
    pat!("SF-M640DF-PRO", "SureFire M640DF-PRO Scout Light Dual Fuel", "optic", "Rifle Weapon Light", "SureFire", "M640DF-PRO", None, "1500 lm Dual Fuel (18650/CR123A)", None, Some(5.56), Some(5.5), "Hard Anodized Black", "BP-LIGHT-IR-LASER", false, "Low-profile swivel-mount patrol rifle light.", &["light", "rifle", "patrol"]),
    pat!("STR-TLR1-HL", "Streamlight TLR-1 HL 1000-Lumen Weapon Light", "optic", "Duty Weapon Light", "Streamlight", "TLR-1 HL", None, "1000 lm LED (2x CR123A)", None, Some(3.39), Some(4.3), "Matte Black", "BP-LIGHT-IR-LASER", false, "Standard patrol handgun & shotgun rail light.", &["light", "patrol"]),

    // --- NFA SUPPRESSORS (6) ---
    pat!("SF-SOCOM556-RC2", "SureFire SOCOM556-RC2 Suppressor (5.56)", "suppressor", "NFA Rifle Suppressor", "SureFire Suppressors", "SOCOM556-RC2", Some("5.56x45mm NATO"), "Fast-Attach QD Welded Inconel", None, Some(6.40), Some(17.0), "Cerakote Black", "BP-SUPPRESSOR", true, "SOCOM-spec full-auto rated 5.56 suppressor (Form 10).", &["nfa", "suppressor", "556", "swat"]),
    pat!("SF-SOCOM762-RC2", "SureFire SOCOM762-RC2 Suppressor (7.62)", "suppressor", "NFA Rifle Suppressor", "SureFire Suppressors", "SOCOM762-RC2", Some(".308 Winchester"), "Fast-Attach QD Welded Inconel", None, Some(8.40), Some(19.5), "Cerakote Black", "BP-SUPPRESSOR", true, "Precision 7.62/.308 DMR & bolt rifle suppressor.", &["nfa", "suppressor", "308", "swat"]),
    pat!("SICO-OMEGA-36M", "SilencerCo Omega 36M Modular Multi-Cal", "suppressor", "NFA Modular Suppressor", "SilencerCo", "Omega 36M", Some("9x19mm Parabellum"), "Modular Weld-Core Multi-Cal", None, Some(6.85), Some(12.5), "Cerakote Black", "BP-SUPPRESSOR", true, "Multi-caliber rifle/PCC/pistol modular suppressor.", &["nfa", "suppressor", "multi-cal"]),
    pat!("DA-SANDMAN-S", "Dead Air Sandman-S KeyMo (.30 Cal)", "suppressor", "NFA Rifle Suppressor", "Dead Air", "Sandman-S", Some(".308 Winchester"), "KeyMo QD Stellite Baffles", None, Some(6.80), Some(17.7), "Cerakote Black", "BP-SUPPRESSOR", true, "Full-auto stellite-baffle .30 cal tactical suppressor.", &["nfa", "suppressor", "308"]),
    pat!("HUX-FLOW-556K", "HUXWRX FLOW 556k Flow-Through (5.56)", "suppressor", "NFA Low-Backpressure Suppressor", "HUXWRX (OSS)", "FLOW 556k", Some("5.56x45mm NATO"), "3D-Printed Flow-Through QD", None, Some(5.50), Some(11.8), "Cerakote Black", "BP-SUPPRESSOR", true, "Zero toxic gas blowback for patrol & entry carbines.", &["nfa", "suppressor", "556", "flow"]),
    pat!("RUG-OBSIDIAN-9", "Rugged Obsidian 9 Modular Pistol Suppressor", "suppressor", "NFA Pistol/PCC Suppressor", "Rugged Suppressors", "Obsidian 9", Some("9x19mm Parabellum"), "User-Serviceable Booster / Tri-Lug", None, Some(7.80), Some(12.7), "Cerakote Black", "BP-SUPPRESSOR", true, "User-serviceable 9mm handgun & MP5/MPX suppressor.", &["nfa", "suppressor", "9mm"]),
];

// ============================================================================
// PUBLIC SEED ENTRYPOINTS
// ============================================================================

pub fn seed_reference_catalogs(conn: &Connection) -> AppResult<()> {
    let now = Utc::now().to_rfc3339();

    // Use a SAVEPOINT so standalone calls from init_pool commit all ~1,100 catalog inserts
    // in a single atomic batch (~15ms) while remaining safe inside an outer transaction!
    conn.execute_batch("SAVEPOINT sp_seed_reference_catalogs;")?;
    let res = (|| -> AppResult<()> {
        // 1. Calibers & Gauges (169)
        {
            let mut stmt = conn.prepare(
                "INSERT OR IGNORE INTO catalog_calibers (id, name, category, aliases_json, metric_designation)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for cal in CALIBER_SEEDS {
                let aliases_json = serde_json::to_string(cal.aliases)?;
                stmt.execute(params![cal.id, cal.name, cal.category, aliases_json, cal.metric])?;
            }
        }

        // 2. Manufacturers (201)
        {
            let mut stmt = conn.prepare(
                "INSERT OR IGNORE INTO catalog_manufacturers (id, name, category, country)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for mfr in MANUFACTURER_SEEDS {
                stmt.execute(params![mfr.id, mfr.name, mfr.category, mfr.country])?;
            }
        }

        // 3. BOM Blueprints (63) & Hierarchical Nodes
        {
            let mut bp_stmt = conn.prepare(
                "INSERT OR IGNORE INTO bom_blueprints (id, code, name, platform_category, description, is_builtin, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)",
            )?;
            let mut node_stmt = conn.prepare(
                "INSERT OR IGNORE INTO bom_blueprint_nodes
                 (id, blueprint_id, parent_node_id, part_code, subsystem, display_name, criticality,
                  is_serialized, service_interval_rounds, service_interval_days, armorer_spec_notes, sort_order)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            )?;

            for bp in BLUEPRINT_SEEDS {
                bp_stmt.execute(params![
                    bp.id,
                    bp.code,
                    bp.name,
                    bp.platform_category,
                    bp.description,
                    &now
                ])?;

                for (idx, node) in bp.nodes.iter().enumerate() {
                    let node_id = format!("node-{}-{}", bp.code, node.part_code);
                    let parent_node_id = node
                        .parent_part_code
                        .map(|p| format!("node-{}-{}", bp.code, p));
                    node_stmt.execute(params![
                        node_id,
                        bp.id,
                        parent_node_id,
                        node.part_code,
                        node.subsystem,
                        node.display_name,
                        node.criticality,
                        if node.is_serialized { 1 } else { 0 },
                        node.service_interval_rounds,
                        node.service_interval_days,
                        node.armorer_spec_notes,
                        (idx as i64) + 1
                    ])?;
                }
            }
        }

        // 4. Pre-Populated Weapon & Marksman Asset Patterns (126)
        {
            let mut pat_stmt = conn.prepare(
                "INSERT OR IGNORE INTO catalog_asset_patterns
                 (id, code, name, category, subcategory, manufacturer_name, model, caliber_name,
                  action_type, barrel_length_in, overall_length_in, weight_oz, finish,
                  blueprint_id, nfa_regulated, notes, tags_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
            )?;
            for p in ASSET_PATTERN_SEEDS {
                let tags_json = serde_json::to_string(p.tags)?;
                pat_stmt.execute(params![
                    p.id,
                    p.code,
                    p.name,
                    p.category,
                    p.subcategory,
                    p.manufacturer_name,
                    p.model,
                    p.caliber_name,
                    p.action_type,
                    p.barrel_length_in,
                    p.overall_length_in,
                    p.weight_oz,
                    p.finish,
                    p.blueprint_id,
                    if p.nfa_regulated { 1 } else { 0 },
                    p.notes,
                    tags_json
                ])?;
            }
        }

        Ok(())
    })();

    match res {
        Ok(()) => {
            conn.execute_batch("RELEASE SAVEPOINT sp_seed_reference_catalogs;")?;
            Ok(())
        }
        Err(e) => {
            let _ = conn.execute_batch(
                "ROLLBACK TO SAVEPOINT sp_seed_reference_catalogs; RELEASE SAVEPOINT sp_seed_reference_catalogs;",
            );
            Err(e)
        }
    }
}

pub fn seed_sample_data(
    conn: &mut Connection,
    admin_user_id: &str,
    admin_name: &str,
    default_site_id: &str,
    workstation_id: &str,
) -> AppResult<()> {
    seed_reference_catalogs(conn)?;

    // Idempotency guard: if expanded sample asset #084 already exists, skip seeding
    let already_seeded: i64 = conn.query_row(
        "SELECT COUNT(*) FROM assets WHERE id = 'asset-mo-084'",
        [],
        |r| r.get(0),
    )?;
    if already_seeded > 0 {
        return Ok(());
    }

    let now_dt = Utc::now();
    let now = now_dt.to_rfc3339();
    let tx = crate::db::begin_immediate(conn)?;

    // 1. Additional example Sites (Default Site + 5 Sites = 6 Total Sites)
    let sites_data = [
        (
            "site-mo-troop-a",
            "DEMO-TRPA",
            "Troop A — West Ridge Armory",
            "Example Training Patrol — Troop A",
            "Training campus, building 1",
            "TRPA",
        ),
        (
            "site-mo-troop-c",
            "DEMO-TRPC",
            "Troop C — North Valley Vault",
            "Example Training Patrol — Troop C",
            "Training campus, building 2",
            "TRPC",
        ),
        (
            "site-mo-troop-d",
            "DEMO-TRPD",
            "Troop D — South Hills Armory",
            "Example Training Patrol — Troop D",
            "Training campus, building 3",
            "TRPD",
        ),
        (
            "site-mo-mdc-pv",
            "CONSV-PVTC",
            "CONSV East Creek Training Center",
            "Example Conservation Unit",
            "Training campus, building 4",
            "CONSV",
        ),
        (
            "site-mo-modoc-ac",
            "ACAD-MAIN",
            "ACAD Training Academy — Central Campus",
            "Example Corrections Unit",
            "Training campus, building 5",
            "ACAD",
        ),
    ];

    for (id, code, name, div, addr, prefix) in sites_data {
        tx.execute(
            "INSERT OR IGNORE INTO sites
             (id, code, name, agency_division, address, tag_prefix, custom_asset_types_json,
              custom_fields_schema_json, active, row_version, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, '[]', '[]', 1, 1, ?7, ?7)",
            params![id, code, name, div, addr, prefix, &now],
        )?;
    }

    // 2. Hierarchical Vaults, Racks, Safes & Ammo Bunkers across all 6 Sites (18 locations)
    let locations_data: Vec<(&str, &str, Option<&str>, &str, &str, &str, i64)> = vec![
        ("loc-hq-vault", default_site_id, None, "vault", "Central Campus Main Armory Vault", "HQ-VA", 250),
        ("loc-hq-rack1", default_site_id, Some("loc-hq-vault"), "rack", "Handgun Locker 1", "HQ-VA-R1", 80),
        ("loc-hq-rack2", default_site_id, Some("loc-hq-vault"), "rack", "Patrol Long Gun Rack 2", "HQ-VA-R2", 60),
        ("loc-hq-ammo", default_site_id, Some("loc-hq-vault"), "cage", "HQ Ammunition Bunker", "HQ-VA-AM", 100000),
        ("loc-trpa-vault", "site-mo-troop-a", None, "vault", "Troop A Primary Vault", "TRPA-V1", 150),
        ("loc-trpa-rack1", "site-mo-troop-a", Some("loc-trpa-vault"), "rack", "Patrol Rifle Rack A", "TRPA-V1-R1", 48),
        ("loc-trpa-safe1", "site-mo-troop-a", Some("loc-trpa-vault"), "safe", "Less-Lethal & Accessories Safe", "TRPA-V1-S1", 36),
        ("loc-trpc-vault", "site-mo-troop-c", None, "vault", "North Valley SWAT Vault", "TRPC-V1", 140),
        ("loc-trpc-nfa", "site-mo-troop-c", Some("loc-trpc-vault"), "safe", "NFA / Precision & Thermal Safe", "TRPC-V1-NFA", 32),
        ("loc-trpd-vault", "site-mo-troop-d", None, "vault", "Troop D Springfield Vault", "TRPD-V1", 120),
        ("loc-trpd-rack1", "site-mo-troop-d", Some("loc-trpd-vault"), "rack", "Troop D Patrol Carbine Rack", "TRPD-V1-R1", 40),
        ("loc-trpd-safe1", "site-mo-troop-d", Some("loc-trpd-vault"), "safe", "Troop D Optics & Sidearm Safe", "TRPD-V1-S1", 40),
        ("loc-mdc-vault", "site-mo-mdc-pv", None, "vault", "CONSV Conservation Education Vault", "CONSV-V1", 120),
        ("loc-mdc-rack1", "site-mo-mdc-pv", Some("loc-mdc-vault"), "rack", "Hunter-Ed & Archery Rack", "CONSV-V1-R1", 60),
        ("loc-mdc-safe1", "site-mo-mdc-pv", Some("loc-mdc-vault"), "safe", "Wildlife Thermal & Field Safe", "CONSV-V1-S1", 30),
        ("loc-modoc-vault", "site-mo-modoc-ac", None, "vault", "ACAD Academy Main Armory", "ACAD-V1", 140),
        ("loc-modoc-rack1", "site-mo-modoc-ac", Some("loc-modoc-vault"), "rack", "Perimeter Rifle & Shotgun Rack", "ACAD-V1-R1", 50),
        ("loc-modoc-ll", "site-mo-modoc-ac", Some("loc-modoc-vault"), "cage", "CERT Less-Lethal & CEW Cage", "ACAD-V1-LL", 50),
    ];

    for (id, site_id, parent_id, loc_type, name, code, cap) in locations_data {
        tx.execute(
            "INSERT OR IGNORE INTO site_locations (id, site_id, parent_id, location_type, name, code, capacity)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, site_id, parent_id, loc_type, name, code, cap],
        )?;
    }

    // Lookup tables for manufacturer_id & caliber_id resolution
    let mfr_id_map: std::collections::HashMap<String, String> = {
        let mut s = tx.prepare("SELECT name, id FROM catalog_manufacturers")?;
        let rows = s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.filter_map(|r| r.ok()).collect()
    };
    let cal_id_map: std::collections::HashMap<String, String> = {
        let mut s = tx.prepare("SELECT name, id FROM catalog_calibers")?;
        let rows = s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        rows.filter_map(|r| r.ok()).collect()
    };
    let pat_map: std::collections::HashMap<&'static str, &AssetPatternSeed> = ASSET_PATTERN_SEEDS
        .iter()
        .map(|p| (p.code, p))
        .collect();

    // 3. 84 Pre-Populated Armory Assets across all 6 sites
    // Format: (id, tag, serial, pattern_code, site_id, loc_id, status, condition, rounds, assigned_name, tax_stamp, cost, custom_notes)
    struct FleetSpec<'a> {
        id: &'a str,
        tag: &'a str,
        serial: &'a str,
        pattern: &'a str,
        site_id: &'a str,
        loc_id: &'a str,
        status: &'a str,
        condition: &'a str,
        rounds: i64,
        assigned_name: Option<&'a str>,
        tax_stamp: Option<&'a str>,
        cost: f64,
        notes: &'a str,
    }

    let fleet: Vec<FleetSpec<'_>> = vec![
        // --- Core 22 Sample Assets (IDs & Tags preserved verbatim) ---
        FleetSpec { id: "asset-mo-001", tag: "DEMO-GLK-001", serial: "MO-G47-88401", pattern: "GLK-47-G5-MOS", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "in_vault", condition: "serviceable", rounds: 3650, assigned_name: None, tax_stamp: None, cost: 538.0, notes: "MSHP standard issue duty sidearm w/ Ameriglo Bold sights." },
        FleetSpec { id: "asset-mo-002", tag: "DEMO-GLK-002", serial: "MO-G47-88402", pattern: "GLK-47-G5-MOS", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "checked_out", condition: "serviceable", rounds: 1420, assigned_name: Some("Sgt. Trainee 1"), tax_stamp: None, cost: 538.0, notes: "Checked out for Patrol District qualification." },
        FleetSpec { id: "asset-mo-003", tag: "DEMO-GLK-003", serial: "MO-G45-77219", pattern: "GLK-45-G5-MOS", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "in_vault", condition: "new", rounds: 450, assigned_name: None, tax_stamp: None, cost: 525.0, notes: "Spare command staff duty pistol." },
        FleetSpec { id: "asset-mo-004", tag: "TRPA-SIG-004", serial: "MO-P320-55190", pattern: "SIG-P320-M17", site_id: "site-mo-troop-a", loc_id: "loc-trpa-vault", status: "in_vault", condition: "serviceable", rounds: 2100, assigned_name: None, tax_stamp: None, cost: 615.0, notes: "Configured with Medium X-Series grip module." },
        FleetSpec { id: "asset-mo-005", tag: "DEMO-AR-005", serial: "CR-MO-104812", pattern: "COLT-M4A1-145", site_id: default_site_id, loc_id: "loc-hq-rack2", status: "in_vault", condition: "serviceable", rounds: 4250, assigned_name: None, tax_stamp: None, cost: 1295.0, notes: "Upgraded to Geissele SSA-E trigger at 3,200 rds; pinned/welded flash hider." },
        FleetSpec { id: "asset-mo-006", tag: "TRPA-AR-006", serial: "DDM4-MO-99301", pattern: "DD-DDM4V7-16", site_id: "site-mo-troop-a", loc_id: "loc-trpa-rack1", status: "in_vault", condition: "serviceable", rounds: 1850, assigned_name: None, tax_stamp: None, cost: 1680.0, notes: "Troop A highway interdiction patrol rifle." },
        FleetSpec { id: "asset-mo-007", tag: "TRPC-SBR-007", serial: "DDMK18-MO-4410", pattern: "DD-MK18-103", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 3100, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2023-0881"), cost: 2150.0, notes: "SWAT Entry Team SBR. Paired with SureFire SOCOM556-RC2." },
        FleetSpec { id: "asset-mo-008", tag: "TRPA-AR-008", serial: "LWRC-MO-66209", pattern: "LWRC-IC-A5", site_id: "site-mo-troop-a", loc_id: "loc-trpa-rack1", status: "in_vault", condition: "serviceable", rounds: 2200, assigned_name: None, tax_stamp: None, cost: 2340.0, notes: "Spiral-fluted barrel; piston cleaned at 2,000 rds." },
        FleetSpec { id: "asset-mo-009", tag: "TRPC-DMR-009", serial: "LMT-MWS-30819", pattern: "LMT-MARSH-308", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "temp_transferred", condition: "serviceable", rounds: 1290, assigned_name: None, tax_stamp: None, cost: 3450.0, notes: "On temporary loan to Troop A for Joint Sniper Sustainment Course." },
        FleetSpec { id: "asset-mo-010", tag: "DEMO-SG-010", serial: "REM870P-71904", pattern: "REM-870-POL", site_id: default_site_id, loc_id: "loc-hq-rack2", status: "in_vault", condition: "serviceable", rounds: 920, assigned_name: None, tax_stamp: None, cost: 745.0, notes: "Wilson ghost ring sights, +2 mag extension." },
        FleetSpec { id: "asset-mo-011", tag: "TRPA-SG-011", serial: "MOSS590-88310", pattern: "MOSS-590A1-20", site_id: "site-mo-troop-a", loc_id: "loc-trpa-safe1", status: "in_vault", condition: "serviceable", rounds: 640, assigned_name: None, tax_stamp: None, cost: 690.0, notes: "Dedicated less-lethal drag-stabilized beanbag shotgun (high-vis furniture)." },
        FleetSpec { id: "asset-mo-012", tag: "TRPC-SG-012", serial: "BENM4-90412", pattern: "BEN-M4-TAC", site_id: "site-mo-troop-c", loc_id: "loc-trpc-vault", status: "in_vault", condition: "serviceable", rounds: 1150, assigned_name: None, tax_stamp: None, cost: 1995.0, notes: "ARGO pistons inspected & cleaned quarterly." },
        FleetSpec { id: "asset-mo-013", tag: "TRPC-BOLT-013", serial: "R700P-MO-3087", pattern: "REM-700-POL", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 1480, assigned_name: None, tax_stamp: None, cost: 1620.0, notes: "Action screws torqued 65 in-lbs; TriggerTech Primary set to 2.5 lbs." },
        FleetSpec { id: "asset-mo-014", tag: "CONSV-RF-014", serial: "RUG1022-40911", pattern: "RUG-1022-CARB", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-rack1", status: "in_vault", condition: "serviceable", rounds: 6200, assigned_name: None, tax_stamp: None, cost: 310.0, notes: "CONSV Hunter Education fleet rifle #14." },
        FleetSpec { id: "asset-mo-015", tag: "CONSV-RF-015", serial: "RUG1022-40912", pattern: "RUG-1022-TD", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-rack1", status: "in_vault", condition: "needs_inspection", rounds: 4800, assigned_name: None, tax_stamp: None, cost: 425.0, notes: "Scheduled for 5,000-round bolt buffer & extractor inspection." },
        FleetSpec { id: "asset-mo-016", tag: "TRPA-LL-016", serial: "DT40-MO-1102", pattern: "DEF-1425-40", site_id: "site-mo-troop-a", loc_id: "loc-trpa-safe1", status: "in_vault", condition: "serviceable", rounds: 85, assigned_name: None, tax_stamp: None, cost: 1180.0, notes: "Zeroed at 25 yards for eXact iMpact 40mm sponge rounds." },
        FleetSpec { id: "asset-mo-017", tag: "CONSV-XB-017", serial: "RAV29X-MO-774", pattern: "RAV-R29X", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-rack1", status: "in_vault", condition: "serviceable", rounds: 160, assigned_name: None, tax_stamp: None, cost: 2499.0, notes: "CONSV Conservation Wildlife Management & Archery Demonstration unit." },
        FleetSpec { id: "asset-mo-018", tag: "CONSV-KNF-018", serial: "BM-140BK-0921", pattern: "BM-140BK-NIM", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-rack1", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 215.0, notes: "Issued for conservation officer backcountry rescue kit." },
        FleetSpec { id: "asset-mo-019", tag: "TRPA-KNF-019", serial: "SPY-PM2-4412", pattern: "SPY-PM2-S45", site_id: "site-mo-troop-a", loc_id: "loc-trpa-safe1", status: "in_vault", condition: "new", rounds: 0, assigned_name: None, tax_stamp: None, cost: 195.0, notes: "Troop A tactical rescue kit folder." },
        FleetSpec { id: "asset-mo-020", tag: "DEMO-OPT-020", serial: "AIM-CM5S-5501", pattern: "AIM-COMPM5S", site_id: default_site_id, loc_id: "loc-hq-rack2", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 890.0, notes: "Lithium AAA installed; annual swap due next cycle." },
        FleetSpec { id: "asset-mo-021", tag: "TRPC-OPT-021", serial: "TRJ-TA31-8892", pattern: "TRJ-ACOG-TA31", site_id: "site-mo-troop-c", loc_id: "loc-trpc-vault", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 1295.0, notes: "Red chevron 5.56 BDC reticle." },
        FleetSpec { id: "asset-mo-022", tag: "TRPC-SUP-022", serial: "SF-RC2-55691", pattern: "SF-SOCOM556-RC2", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 2900, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2023-0882"), cost: 1120.0, notes: "Verified concentric on TRPC-SBR-007 (MK18)." },

        // --- Phase 2 Expansion: +62 Additional Diverse Assets (Total = 84!) ---
        // Central Campus HQ Central Armory (additional)
        FleetSpec { id: "asset-mo-023", tag: "DEMO-GLK-023", serial: "MO-G17-61001", pattern: "GLK-17-G5-MOS", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "in_vault", condition: "serviceable", rounds: 2400, assigned_name: None, tax_stamp: None, cost: 538.0, notes: "Academy recruit qualification sidearm #1." },
        FleetSpec { id: "asset-mo-024", tag: "DEMO-GLK-024", serial: "MO-G19-61002", pattern: "GLK-19-G5-MOS", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "checked_out", condition: "serviceable", rounds: 1890, assigned_name: Some("Inv. Trainee 4"), tax_stamp: None, cost: 525.0, notes: "Division of Drug & Crime Control plainclothes duty issue." },
        FleetSpec { id: "asset-mo-025", tag: "DEMO-GLK-025", serial: "MO-G43X-61003", pattern: "GLK-43X-MOS", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "in_vault", condition: "new", rounds: 250, assigned_name: None, tax_stamp: None, cost: 485.0, notes: "Executive security detail backup pistol." },
        FleetSpec { id: "asset-mo-026", tag: "DEMO-STAC-026", serial: "MO-STACP-2011A", pattern: "STAC-P-DPO", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "in_vault", condition: "serviceable", rounds: 2800, assigned_name: None, tax_stamp: None, cost: 2399.0, notes: "MSHP Special Emergency Response Team (SERT) pistol." },
        FleetSpec { id: "asset-mo-027", tag: "DEMO-COLT-027", serial: "MO-1911-HG01", pattern: "COLT-1911-GOV", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "in_vault", condition: "serviceable", rounds: 150, assigned_name: None, tax_stamp: None, cost: 1095.0, notes: "Honor Guard ceremonial sidearm." },
        FleetSpec { id: "asset-mo-028", tag: "DEMO-M1G-028", serial: "USGI-4290881", pattern: "CMP-M1-GARAND", site_id: default_site_id, loc_id: "loc-hq-rack2", status: "in_vault", condition: "serviceable", rounds: 320, assigned_name: None, tax_stamp: None, cost: 950.0, notes: "Honor Guard 21-gun salute rifle (blank adapter fitted)." },
        FleetSpec { id: "asset-mo-029", tag: "DEMO-BCM-029", serial: "BCM-MO-14501", pattern: "BCM-RECCE-145", site_id: default_site_id, loc_id: "loc-hq-rack2", status: "in_vault", condition: "serviceable", rounds: 1940, assigned_name: None, tax_stamp: None, cost: 1540.0, notes: "Central HQ rapid response patrol rifle." },
        FleetSpec { id: "asset-mo-030", tag: "DEMO-FN-030", serial: "FN15-MO-88201", pattern: "FN-FN15-PAT", site_id: default_site_id, loc_id: "loc-hq-rack2", status: "in_vault", condition: "serviceable", rounds: 1120, assigned_name: None, tax_stamp: None, cost: 1250.0, notes: "HQ Motor Pool reserve carbine." },
        FleetSpec { id: "asset-mo-031", tag: "DEMO-RUG-031", serial: "MK4-MO-22014", pattern: "RUG-MK4-2245", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "in_vault", condition: "serviceable", rounds: 4300, assigned_name: None, tax_stamp: None, cost: 520.0, notes: "Academy remedial trigger-control trainer." },
        FleetSpec { id: "asset-mo-032", tag: "DEMO-TSR-032", serial: "AX7-MO-99101", pattern: "AXON-TASER-7", site_id: default_site_id, loc_id: "loc-hq-vault", status: "in_vault", condition: "serviceable", rounds: 18, assigned_name: None, tax_stamp: None, cost: 1820.0, notes: "Docked & firmware synced to current quarterly cycle." },
        FleetSpec { id: "asset-mo-033", tag: "DEMO-TSR-033", serial: "AX10-MO-99102", pattern: "AXON-TASER-10", site_id: default_site_id, loc_id: "loc-hq-vault", status: "checked_out", condition: "new", rounds: 4, assigned_name: Some("Cpl. Trainee 2"), tax_stamp: None, cost: 2450.0, notes: "Field pilot evaluation TASER 10." },
        FleetSpec { id: "asset-mo-034", tag: "DEMO-OPT-034", serial: "ACRO-MO-3301", pattern: "AIM-ACRO-P2", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "in_vault", condition: "new", rounds: 0, assigned_name: None, tax_stamp: None, cost: 599.0, notes: "Mounted spare for MSHP Glock 47 MOS fleet." },
        FleetSpec { id: "asset-mo-035", tag: "DEMO-WML-035", serial: "SFX3-MO-7701", pattern: "SF-X300U-B", site_id: default_site_id, loc_id: "loc-hq-rack1", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 289.0, notes: "Patrol handgun duty light." },
        FleetSpec { id: "asset-mo-036", tag: "DEMO-KNF-036", serial: "BMINF-MO-330", pattern: "BM-3300-INF", site_id: default_site_id, loc_id: "loc-hq-vault", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 425.0, notes: "SERT armorers issued OTF rescue knife." },

        // Troop A — West Ridge Armory (additional)
        FleetSpec { id: "asset-mo-037", tag: "TRPA-GLK-037", serial: "MO-G47-91101", pattern: "GLK-47-G5-MOS", site_id: "site-mo-troop-a", loc_id: "loc-trpa-vault", status: "in_vault", condition: "serviceable", rounds: 1680, assigned_name: None, tax_stamp: None, cost: 538.0, notes: "Troop A Kansas City metro patrol sidearm." },
        FleetSpec { id: "asset-mo-038", tag: "TRPA-P365-038", serial: "MO-365XL-2104", pattern: "SIG-P365-XL", site_id: "site-mo-troop-a", loc_id: "loc-trpa-vault", status: "in_vault", condition: "serviceable", rounds: 1200, assigned_name: None, tax_stamp: None, cost: 599.0, notes: "Troop A undercover narcotics backup." },
        FleetSpec { id: "asset-mo-039", tag: "TRPA-MP9-039", serial: "SW-MP9-50421", pattern: "SW-MP9-20-OR", site_id: "site-mo-troop-a", loc_id: "loc-trpa-vault", status: "in_vault", condition: "serviceable", rounds: 2150, assigned_name: None, tax_stamp: None, cost: 575.0, notes: "Task force cross-assigned duty pistol." },
        FleetSpec { id: "asset-mo-040", tag: "TRPA-WAL-040", serial: "WAL-PDP-81204", pattern: "WAL-PDP-FS45", site_id: "site-mo-troop-a", loc_id: "loc-trpa-vault", status: "in_vault", condition: "new", rounds: 320, assigned_name: None, tax_stamp: None, cost: 649.0, notes: "Evaluation pool duty pistol." },
        FleetSpec { id: "asset-mo-041", tag: "TRPA-ECH-041", serial: "SPR-ECH-44901", pattern: "SPR-ECHELON", site_id: "site-mo-troop-a", loc_id: "loc-trpa-vault", status: "in_vault", condition: "new", rounds: 210, assigned_name: None, tax_stamp: None, cost: 625.0, notes: "COG modular chassis trial unit." },
        FleetSpec { id: "asset-mo-042", tag: "TRPA-AR-042", serial: "BCM-MO-16402", pattern: "BCM-RECCE-16", site_id: "site-mo-troop-a", loc_id: "loc-trpa-rack1", status: "checked_out", condition: "serviceable", rounds: 2740, assigned_name: Some("Tpr. Trainee 6"), tax_stamp: None, cost: 1580.0, notes: "Assigned to Patrol Cruiser #418 (I-70 corridor)." },
        FleetSpec { id: "asset-mo-043", tag: "TRPA-AR-043", serial: "LMT-ML-70912", pattern: "LMT-MARSL-16", site_id: "site-mo-troop-a", loc_id: "loc-trpa-rack1", status: "in_vault", condition: "serviceable", rounds: 1410, assigned_name: None, tax_stamp: None, cost: 2420.0, notes: "Monolithic upper patrol supervisor rifle." },
        FleetSpec { id: "asset-mo-044", tag: "TRPA-SG-044", serial: "BER1301-MO-88", pattern: "BER-1301-TAC", site_id: "site-mo-troop-a", loc_id: "loc-trpa-rack1", status: "in_vault", condition: "new", rounds: 310, assigned_name: None, tax_stamp: None, cost: 1690.0, notes: "B-Link fast-cycling patrol entry shotgun." },
        FleetSpec { id: "asset-mo-045", tag: "TRPA-PCC-045", serial: "CZSC-MO-55012", pattern: "CZ-SCORP-3", site_id: "site-mo-troop-a", loc_id: "loc-trpa-rack1", status: "in_vault", condition: "serviceable", rounds: 1920, assigned_name: None, tax_stamp: None, cost: 1120.0, notes: "Indoor range qualification PCC." },
        FleetSpec { id: "asset-mo-046", tag: "TRPA-OPT-046", serial: "AIMPRO-MO-401", pattern: "AIM-PRO", site_id: "site-mo-troop-a", loc_id: "loc-trpa-safe1", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 479.0, notes: "Spare patrol carbine optic." },
        FleetSpec { id: "asset-mo-047", tag: "TRPA-WML-047", serial: "SFM640-MO-209", pattern: "SF-M640DF-PRO", site_id: "site-mo-troop-a", loc_id: "loc-trpa-safe1", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 329.0, notes: "Scout Light Dual Fuel on M-LOK mount." },
        FleetSpec { id: "asset-mo-048", tag: "TRPA-TSR-048", serial: "AX7-TRPA-302", pattern: "AXON-TASER-7", site_id: "site-mo-troop-a", loc_id: "loc-trpa-safe1", status: "in_vault", condition: "serviceable", rounds: 11, assigned_name: None, tax_stamp: None, cost: 1820.0, notes: "Troop A spare shift CEW." },

        // Troop C — North Valley SWAT / Tactical Vault (additional)
        FleetSpec { id: "asset-mo-049", tag: "TRPC-MCX-049", serial: "SIGMCX-MO-115", pattern: "SIG-MCX-SPEAR", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 1750, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2024-0112"), cost: 2650.0, notes: "SWAT folding-stock vehicle interdiction SBR." },
        FleetSpec { id: "asset-mo-050", tag: "TRPC-SCAR-050", serial: "FNSC17-MO-762", pattern: "FN-SCAR-17S", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 980, assigned_name: None, tax_stamp: None, cost: 3580.0, notes: "Heavy barrier-penetration overwatch rifle." },
        FleetSpec { id: "asset-mo-051", tag: "TRPC-KAC-051", serial: "KACSR15-MO-88", pattern: "KAC-SR15-16", site_id: "site-mo-troop-c", loc_id: "loc-trpc-vault", status: "in_vault", condition: "serviceable", rounds: 3420, assigned_name: None, tax_stamp: None, cost: 2990.0, notes: "SWAT Team Leader carbine." },
        FleetSpec { id: "asset-mo-052", tag: "TRPC-HK-052", serial: "HK416-MO-5561", pattern: "HK-MR556-A1", site_id: "site-mo-troop-c", loc_id: "loc-trpc-vault", status: "in_vault", condition: "serviceable", rounds: 2180, assigned_name: None, tax_stamp: None, cost: 3295.0, notes: "High-round-count piston tactical rifle." },
        FleetSpec { id: "asset-mo-053", tag: "TRPC-TIK-053", serial: "T3X-MO-65001", pattern: "TIK-T3X-TACA1", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 840, assigned_name: None, tax_stamp: None, cost: 2195.0, notes: "Primary SWAT precision 6.5 Creedmoor sniper chassis." },
        FleetSpec { id: "asset-mo-054", tag: "TRPC-MP5-054", serial: "HKMP5-MO-9001", pattern: "HK-MP5A3", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 8450, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2019-0044"), cost: 3150.0, notes: "Bolt gap measured 0.35mm (in spec); 80-deg locking piece installed." },
        FleetSpec { id: "asset-mo-055", tag: "TRPC-MPX-055", serial: "SIGMPX-MO-451", pattern: "SIG-MPX-K", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 2610, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2024-0219"), cost: 2290.0, notes: "Dignitary protection covert bag gun." },
        FleetSpec { id: "asset-mo-056", tag: "TRPC-APC-056", serial: "BTAPC9-MO-309", pattern: "BT-APC9-PRO", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "new", rounds: 620, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2025-0018"), cost: 2640.0, notes: "Hydraulic-buffered SWAT entry subgun." },
        FleetSpec { id: "asset-mo-057", tag: "TRPC-SBS-057", serial: "M590BR-MO-141", pattern: "MOSS-590-SHK", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 410, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2022-0510"), cost: 895.0, notes: "Dedicated frangible-slug door breacher." },
        FleetSpec { id: "asset-mo-058", tag: "TRPC-SUP-058", serial: "SF-RC2-76211", pattern: "SF-SOCOM762-RC2", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 1120, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2023-0883"), cost: 1295.0, notes: "Paired with LMT MARS-H & Rem 700 Police." },
        FleetSpec { id: "asset-mo-059", tag: "TRPC-SUP-059", serial: "HUX-556K-902", pattern: "HUX-FLOW-556K", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "new", rounds: 480, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2025-0091"), cost: 1180.0, notes: "Flow-through suppressor assigned to SIG MCX Spear LT." },
        FleetSpec { id: "asset-mo-060", tag: "TRPC-SUP-060", serial: "SICO-36M-4412", pattern: "SICO-OMEGA-36M", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 1560, assigned_name: None, tax_stamp: Some("ATF-FORM10-MO-2023-0404"), cost: 1140.0, notes: "Tri-lug configured for MP5A3 / APC9." },
        FleetSpec { id: "asset-mo-061", tag: "TRPC-OPT-061", serial: "NF-ATACR-416A", pattern: "NF-ATACR-416", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 2550.0, notes: "Mounted on Tikka T3x TAC A1; 100-yd zero verified." },
        FleetSpec { id: "asset-mo-062", tag: "TRPC-OPT-062", serial: "VTX-RZR3-110A", pattern: "VTX-RZR-110", site_id: "site-mo-troop-c", loc_id: "loc-trpc-vault", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 2499.0, notes: "Cantilever-mounted 1-10x LPVO for KAC SR-15." },
        FleetSpec { id: "asset-mo-063", tag: "TRPC-NVG-063", serial: "L3-PVS14-WP09", pattern: "L3-PVS14-WP", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 4295.0, notes: "ITAR Gen3 White Phosphor monocular; batteries stored separately." },
        FleetSpec { id: "asset-mo-064", tag: "TRPC-IR-064", serial: "L3-PEQ15-4410", pattern: "L3-PEQ15-ATPIAL", site_id: "site-mo-troop-c", loc_id: "loc-trpc-nfa", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 2150.0, notes: "Co-aligned IR laser on MK18 entry carbine." },
        FleetSpec { id: "asset-mo-065", tag: "TRPC-KNF-065", serial: "MT-UT-88201", pattern: "MT-ULTRATECH", site_id: "site-mo-troop-c", loc_id: "loc-trpc-vault", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 345.0, notes: "SWAT medic/breacher OTF knife." },

        // Troop D — South Hills Armory (Southwest)
        FleetSpec { id: "asset-mo-066", tag: "TRPD-GLK-066", serial: "MO-G47-74001", pattern: "GLK-47-G5-MOS", site_id: "site-mo-troop-d", loc_id: "loc-trpd-safe1", status: "in_vault", condition: "serviceable", rounds: 1340, assigned_name: None, tax_stamp: None, cost: 538.0, notes: "Troop D Springfield patrol sidearm." },
        FleetSpec { id: "asset-mo-067", tag: "TRPD-P226-067", serial: "SIG226-MO-441", pattern: "SIG-P226-LEG", site_id: "site-mo-troop-d", loc_id: "loc-trpd-safe1", status: "in_vault", condition: "serviceable", rounds: 2950, assigned_name: None, tax_stamp: None, cost: 1399.0, notes: "Senior instructor DA/SA demonstration pistol." },
        FleetSpec { id: "asset-mo-068", tag: "TRPD-BER-068", serial: "BER92-MO-8821", pattern: "BER-92FS", site_id: "site-mo-troop-d", loc_id: "loc-trpd-safe1", status: "in_repair", condition: "needs_repair", rounds: 14900, assigned_name: None, tax_stamp: None, cost: 695.0, notes: "On armorer bench for 15,000-rd preventive locking block & TRS kit." },
        FleetSpec { id: "asset-mo-069", tag: "TRPD-AR-069", serial: "COLT-MO-6920D", pattern: "COLT-LE6920-16", site_id: "site-mo-troop-d", loc_id: "loc-trpd-rack1", status: "in_vault", condition: "serviceable", rounds: 2650, assigned_name: None, tax_stamp: None, cost: 1180.0, notes: "Troop D I-44 corridor patrol carbine." },
        FleetSpec { id: "asset-mo-070", tag: "TRPD-AR-070", serial: "DDM4-MO-74011", pattern: "DD-DDM4V7-16", site_id: "site-mo-troop-d", loc_id: "loc-trpd-rack1", status: "checked_out", condition: "serviceable", rounds: 1190, assigned_name: Some("Tpr. Trainee 5"), tax_stamp: None, cost: 1680.0, notes: "Checked out for Ozark regional active-shooter exercise." },
        FleetSpec { id: "asset-mo-071", tag: "TRPD-BOLT-071", serial: "SAV110-MO-659", pattern: "SAV-110-TAC", site_id: "site-mo-troop-d", loc_id: "loc-trpd-rack1", status: "in_vault", condition: "serviceable", rounds: 620, assigned_name: None, tax_stamp: None, cost: 895.0, notes: "Southwest region marksman backup rifle." },
        FleetSpec { id: "asset-mo-072", tag: "TRPD-SG-072", serial: "BENM2-MO-3012", pattern: "BEN-M2-TAC", site_id: "site-mo-troop-d", loc_id: "loc-trpd-rack1", status: "in_vault", condition: "serviceable", rounds: 780, assigned_name: None, tax_stamp: None, cost: 1450.0, notes: "Inertia patrol shotgun — zero gas fouling." },
        FleetSpec { id: "asset-mo-073", tag: "TRPD-OPT-073", serial: "EOT-EXPS-7401", pattern: "EOT-EXPS3-0", site_id: "site-mo-troop-d", loc_id: "loc-trpd-safe1", status: "in_vault", condition: "serviceable", rounds: 0, assigned_name: None, tax_stamp: None, cost: 699.0, notes: "Holographic optic spare." },

        // CONSV East Creek Training Center (Conservation, Wildlife, Archery & Hunter-Ed)
        FleetSpec { id: "asset-mo-074", tag: "CONSV-REV-074", serial: "SW686-CONSV-357", pattern: "SW-686-4", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-safe1", status: "in_vault", condition: "serviceable", rounds: 890, assigned_name: None, tax_stamp: None, cost: 899.0, notes: "Conservation Agent wildlife dispatch & field revolver." },
        FleetSpec { id: "asset-mo-075", tag: "CONSV-RF-075", serial: "CZ457-CONSV-221", pattern: "CZ-457-VARM", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-rack1", status: "in_vault", condition: "serviceable", rounds: 2350, assigned_name: None, tax_stamp: None, cost: 685.0, notes: "Advanced youth marksmanship clinic precision rimfire." },
        FleetSpec { id: "asset-mo-076", tag: "CONSV-LVR-076", serial: "MAR1895-CONSV01", pattern: "MAR-1895-SBL", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-rack1", status: "in_vault", condition: "serviceable", rounds: 140, assigned_name: None, tax_stamp: None, cost: 1425.0, notes: "Backcountry black bear management field rifle." },
        FleetSpec { id: "asset-mo-077", tag: "CONSV-MZL-077", serial: "CVA50-CONSV-901", pattern: "CVA-ACCURA-MRX", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-rack1", status: "in_vault", condition: "serviceable", rounds: 95, assigned_name: None, tax_stamp: None, cost: 649.0, notes: "Alternative-methods hunting clinic inline muzzleloader." },
        FleetSpec { id: "asset-mo-078", tag: "CONSV-OU-078", serial: "BRN725-CONSV-12", pattern: "BRN-CIT-725", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-rack1", status: "in_vault", condition: "serviceable", rounds: 4120, assigned_name: None, tax_stamp: None, cost: 2890.0, notes: "East Creek trap/skeet range instructor shotgun." },
        FleetSpec { id: "asset-mo-079", tag: "CONSV-XB-079", serial: "EXC400-CONSV-08", pattern: "EXC-ASSN-400", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-rack1", status: "in_vault", condition: "serviceable", rounds: 210, assigned_name: None, tax_stamp: None, cost: 1599.0, notes: "Recurve crossbow demonstration unit." },
        FleetSpec { id: "asset-mo-080", tag: "CONSV-THM-080", serial: "PULXP50-CONSV04", pattern: "PUL-THM2-XP50", site_id: "site-mo-mdc-pv", loc_id: "loc-mdc-safe1", status: "checked_out", condition: "serviceable", rounds: 0, assigned_name: Some("Biologist Trainee 3"), tax_stamp: None, cost: 5299.0, notes: "Checked out for Ozark nocturnal feral-hog population survey." },

        // ACAD Training Academy — Central Campus (Corrections Perimeter & CERT)
        FleetSpec { id: "asset-mo-081", tag: "ACAD-M14-081", serial: "RUGM14-DOC-01", pattern: "RUG-MINI14-TAC", site_id: "site-mo-modoc-ac", loc_id: "loc-modoc-rack1", status: "in_vault", condition: "serviceable", rounds: 3180, assigned_name: None, tax_stamp: None, cost: 1095.0, notes: "ACAD perimeter tower qualification rifle #1." },
        FleetSpec { id: "asset-mo-082", tag: "ACAD-GL6-082", serial: "PENN40-DOC-06", pattern: "PENN-GL6-40", site_id: "site-mo-modoc-ac", loc_id: "loc-modoc-ll", status: "in_vault", condition: "serviceable", rounds: 120, assigned_name: None, tax_stamp: None, cost: 2890.0, notes: "CERT 6-shot 40mm rotary less-lethal launcher." },
        FleetSpec { id: "asset-mo-083", tag: "ACAD-PBL-083", serial: "PBLVKS-DOC-14", pattern: "PBL-VKS-PRO", site_id: "site-mo-modoc-ac", loc_id: "loc-modoc-ll", status: "in_vault", condition: "serviceable", rounds: 640, assigned_name: None, tax_stamp: None, cost: 1295.0, notes: "CERT HPA .68 cal PepperBall launcher; hydro test current." },
        FleetSpec { id: "asset-mo-084", tag: "ACAD-SG-084", serial: "REM870-DOC-84", pattern: "REM-870-POL", site_id: "site-mo-modoc-ac", loc_id: "loc-modoc-rack1", status: "in_vault", condition: "serviceable", rounds: 1450, assigned_name: None, tax_stamp: None, cost: 745.0, notes: "Correctional transport escort 12-gauge shotgun." },
    ];

    let acq_date = (now_dt - Duration::days(320)).format("%Y-%m-%d").to_string();
    let last_cleaned = (now_dt - Duration::days(24)).to_rfc3339();
    let last_inspected = (now_dt - Duration::days(15)).to_rfc3339();

    for f in &fleet {
        let pat = pat_map
            .get(f.pattern)
            .expect("All sample fleet pattern codes exist in ASSET_PATTERN_SEEDS");
        let barcode = format!("MO-{}", f.tag);
        let mfr_id = mfr_id_map.get(pat.manufacturer_name).map(|s| s.as_str());
        let cal_id = pat
            .caliber_name
            .and_then(|c| cal_id_map.get(c))
            .map(|s| s.as_str());

        tx.execute(
            "INSERT OR IGNORE INTO assets
             (id, asset_tag, barcode_value, serial_number, category, subcategory,
              manufacturer_id, manufacturer_name, model, caliber_id, caliber_name,
              action_type, barrel_length_in, overall_length_in, weight_oz, finish,
              site_id, location_id, status, condition, round_count,
              assigned_user_id, assigned_user_name, blueprint_id,
              nfa_regulated, nfa_tax_stamp, acquisition_date, acquisition_cost,
              last_cleaned_at, last_inspected_at, custom_fields_json, notes,
              row_version, created_at, updated_at)
             VALUES
             (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
              ?17, ?18, ?19, ?20, ?21, NULL, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29,
              '{}', ?30, 1, ?31, ?31)",
            params![
                f.id, f.tag, barcode, f.serial, pat.category, pat.subcategory,
                mfr_id, pat.manufacturer_name, pat.model, cal_id, pat.caliber_name,
                pat.action_type, pat.barrel_length_in, pat.overall_length_in, pat.weight_oz, pat.finish,
                f.site_id, f.loc_id, f.status, f.condition, f.rounds,
                f.assigned_name, pat.blueprint_id,
                if pat.nfa_regulated { 1 } else { 0 }, f.tax_stamp, &acq_date, f.cost,
                &last_cleaned, &last_inspected, f.notes, &now
            ],
        )?;

        let comps =
            instantiate_blueprint_for_asset_tx(&tx, f.id, pat.blueprint_id, Some(pat.manufacturer_name))?;
        if f.rounds > 0 && !comps.is_empty() {
            tx.execute(
                "UPDATE asset_components SET round_count = ?1 WHERE asset_id = ?2",
                params![f.rounds, f.id],
            )?;
        }
    }

    // 4. Historical Part Evolution & Repair Work Orders
    let swap_time = (now_dt - Duration::days(65)).to_rfc3339();
    let repair_time = (now_dt - Duration::days(20)).to_rfc3339();

    // 4a. Trigger upgrade on asset-mo-005 (Colt M4A1): Factory Mil-Spec -> Geissele SSA-E
    let old_trig_id: Option<String> = tx
        .query_row(
            "SELECT id FROM asset_components WHERE asset_id = 'asset-mo-005' AND part_code = 'AR15-LWR-FCG-001' AND status = 'installed' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    if let Some(old_id) = old_trig_id {
        let old_parent: Option<String> = tx
            .query_row(
                "SELECT parent_component_id FROM asset_components WHERE id = ?1",
                params![&old_id],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        let orig_install = (now_dt - Duration::days(320)).to_rfc3339();
        tx.execute(
            "UPDATE asset_components SET installed_at = ?1 WHERE asset_id = 'asset-mo-005'",
            params![&orig_install],
        )?;
        tx.execute(
            "UPDATE asset_components
             SET status = 'replaced', removed_at = ?1, round_count = 3200, disposition = 'returned_to_stock',
                 notes = 'Factory mil-spec trigger removed during patrol marksman upgrade.'
             WHERE id = ?2",
            params![&swap_time, &old_id],
        )?;
        let new_trig_id = format!("comp-geissele-{}", Uuid::new_v4());
        tx.execute(
            "INSERT INTO asset_components
             (id, asset_id, blueprint_node_id, parent_component_id, part_code, subsystem, display_name,
              criticality, is_serialized, manufacturer_name, part_number, component_serial, is_aftermarket,
              condition, status, round_count, service_interval_rounds, service_interval_days,
              installed_at, removed_at, disposition, replaces_component_id, armorer_spec_notes, notes)
             VALUES
             (?1, 'asset-mo-005', 'node-BP-AR15-DI-AR15-LWR-FCG-001', ?2, 'AR15-LWR-FCG-001', 'Fire Control Group',
              'Trigger & Trigger Spring (Geissele SSA-E)', 'SAFETY_CRITICAL', 0, 'Geissele Automatics', '05-160',
              NULL, 1, 'serviceable', 'installed', 1050, 10000, NULL, ?3, NULL, NULL, ?4,
              'Two-stage 3.5 lb match trigger; verify sear engagement and positive SAFE block.',
              'Upgraded at 3,200 rifle rounds; function-checked & test-fired 20 rds.')",
            params![&new_trig_id, &old_parent, &swap_time, &old_id],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO repair_work_orders
             (id, work_order_number, asset_id, batch_id, work_type, status, priority, summary,
              armorer_user_id, armorer_name, gauge_readings_json, function_check_passed,
              labor_minutes, parts_cost, detailed_notes, created_at, completed_at)
             VALUES
             ('wo-sample-001', 'WO-2026-0101', 'asset-mo-005', NULL, 'upgrade', 'completed', 'normal',
              'Upgraded factory FCG trigger to Geissele SSA-E (PN 05-160)',
              ?1, ?2, '{\"trigger_pull_lbs\": 3.6, \"headspace_go\": \"PASS\", \"headspace_nogo\": \"PASS\"}',
              1, 35, 240.0, 'Installed Geissele SSA-E two-stage trigger. Verified disconnector timing and safe-selector block. Test fired 20 rds 5.56 M193.',
              ?3, ?3)",
            params![admin_user_id, admin_name, &swap_time],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO component_history
             (id, asset_id, component_id, part_code, component_name, work_order_id, action,
              performed_by_user_id, performed_by_name, old_part_summary, new_part_summary,
              gauge_readings_json, notes, occurred_at)
             VALUES
             ('ch-sample-001', 'asset-mo-005', ?1, 'AR15-LWR-FCG-001', 'Trigger & Trigger Spring', 'wo-sample-001', 'upgraded',
              ?2, ?3, 'Colt OEM Mil-Spec Trigger (3,200 rds) -> returned_to_stock',
              'Geissele Automatics SSA-E (PN: 05-160, Aftermarket)',
              '{\"trigger_pull_lbs\": 3.6}', 'Patrol marksman trigger upgrade completed & verified.', ?4)",
            params![&new_trig_id, admin_user_id, admin_name, &swap_time],
        )?;
    }

    // 4b. Charging handle repair on asset-mo-005
    let chg_id: Option<String> = tx
        .query_row(
            "SELECT id FROM asset_components WHERE asset_id = 'asset-mo-005' AND part_code = 'AR15-UPR-CHG-004' AND status = 'installed' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    if let Some(cid) = chg_id {
        tx.execute(
            "UPDATE asset_components SET status = 'repaired', condition = 'serviceable',
             notes = 'Replaced fatigued latch roll pin & latch spring; latch tension restored.'
             WHERE id = ?1",
            params![&cid],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO repair_work_orders
             (id, work_order_number, asset_id, batch_id, work_type, status, priority, summary,
              armorer_user_id, armorer_name, gauge_readings_json, function_check_passed,
              labor_minutes, parts_cost, detailed_notes, created_at, completed_at)
             VALUES
             ('wo-sample-002', 'WO-2026-0142', 'asset-mo-005', NULL, 'repair', 'completed', 'normal',
              'Repaired charging handle latch spring & roll pin',
              ?1, ?2, NULL, 1, 15, 8.50,
              'Latch failed to capture upper notch during rapid malfunction drill. Installed heavy-duty latch spring & new coiled roll pin.',
              ?3, ?3)",
            params![admin_user_id, admin_name, &repair_time],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO component_history
             (id, asset_id, component_id, part_code, component_name, work_order_id, action,
              performed_by_user_id, performed_by_name, old_part_summary, new_part_summary,
              gauge_readings_json, notes, occurred_at)
             VALUES
             ('ch-sample-002', 'asset-mo-005', ?1, 'AR15-UPR-CHG-004', 'Charging Handle (Body/Latch/Spring/Pin)', 'wo-sample-002', 'repaired',
              ?2, ?3, 'Colt OEM Charging Handle (weak latch spring)', 'Repaired w/ HD Latch Spring & Coiled Pin',
              NULL, 'Latch engagement verified under rapid manual cycling.', ?4)",
            params![&cid, admin_user_id, admin_name, &repair_time],
        )?;
    }

    // 4c. Preventive RSA replacement on Glock 47 (asset-mo-001)
    let rsa_id: Option<String> = tx
        .query_row(
            "SELECT id FROM asset_components WHERE asset_id = 'asset-mo-001' AND part_code = 'GLK5-SLD-RSA-003' AND status = 'installed' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .ok();
    if let Some(old_rsa) = rsa_id {
        let orig_install = (now_dt - Duration::days(300)).to_rfc3339();
        tx.execute(
            "UPDATE asset_components SET installed_at = ?1 WHERE asset_id = 'asset-mo-001'",
            params![&orig_install],
        )?;
        let rsa_parent: Option<String> = tx
            .query_row(
                "SELECT parent_component_id FROM asset_components WHERE id = ?1",
                params![&old_rsa],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        tx.execute(
            "UPDATE asset_components SET status = 'replaced', removed_at = ?1, round_count = 3500, disposition = 'discarded'
             WHERE id = ?2",
            params![&repair_time, &old_rsa],
        )?;
        let new_rsa = format!("comp-rsa-{}", Uuid::new_v4());
        tx.execute(
            "INSERT INTO asset_components
             (id, asset_id, blueprint_node_id, parent_component_id, part_code, subsystem, display_name,
              criticality, is_serialized, manufacturer_name, part_number, component_serial, is_aftermarket,
              condition, status, round_count, service_interval_rounds, service_interval_days,
              installed_at, removed_at, disposition, replaces_component_id, armorer_spec_notes, notes)
             VALUES
             (?1, 'asset-mo-001', 'node-BP-PISTOL-GLOCK-GEN5-MOS-GLK5-SLD-RSA-003', ?2, 'GLK5-SLD-RSA-003', 'Gen5 MOS Slide Assembly',
              'Gen5 Dual Recoil Spring Assembly (RSA)', 'WEAR_ITEM', 0, 'Glock', 'SP33379', NULL, 0,
              'new', 'installed', 150, 5000, NULL, ?3, NULL, NULL, ?4,
              'Gen 5 dual-spring RSA; replace every 5,000 rds.', 'Preventive 3,500-rd armorer swap; passed vertical recoil spring test.')",
            params![&new_rsa, &rsa_parent, &repair_time, &old_rsa],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO repair_work_orders
             (id, work_order_number, asset_id, batch_id, work_type, status, priority, summary,
              armorer_user_id, armorer_name, gauge_readings_json, function_check_passed,
              labor_minutes, parts_cost, detailed_notes, created_at, completed_at)
             VALUES
             ('wo-sample-003', 'WO-2026-0155', 'asset-mo-001', NULL, 'preventive_maintenance', 'completed', 'normal',
              'Preventive Glock Gen5 RSA replacement (SP33379)',
              ?1, ?2, '{\"trigger_pull_lbs\": 5.4, \"striker_channel_dry\": true}', 1, 20, 22.0,
              'Replaced RSA at 3,500 rds; verified dry striker channel and 2/3 cruciform sear engagement.',
              ?3, ?3)",
            params![admin_user_id, admin_name, &repair_time],
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO component_history
             (id, asset_id, component_id, part_code, component_name, work_order_id, action,
              performed_by_user_id, performed_by_name, old_part_summary, new_part_summary,
              gauge_readings_json, notes, occurred_at)
             VALUES
             ('ch-sample-003', 'asset-mo-001', ?1, 'GLK5-SLD-RSA-003', 'Gen5 Dual Recoil Spring Assembly (RSA)', 'wo-sample-003', 'replaced',
              ?2, ?3, 'Glock OEM RSA (3,500 rds) -> discarded', 'Glock OEM RSA SP33379 (New)',
              '{\"trigger_pull_lbs\": 5.4}', 'Passed armorer safety & recoil spring return test.', ?4)",
            params![&new_rsa, admin_user_id, admin_name, &repair_time],
        )?;
    }

    // 4d. Open repair work order on Troop D Beretta 92FS (asset-mo-068)
    tx.execute(
        "INSERT OR IGNORE INTO repair_work_orders
         (id, work_order_number, asset_id, batch_id, work_type, status, priority, summary,
          armorer_user_id, armorer_name, gauge_readings_json, function_check_passed,
          labor_minutes, parts_cost, detailed_notes, created_at, completed_at)
         VALUES
         ('wo-sample-004', 'WO-2026-0188', 'asset-mo-068', NULL, 'preventive_maintenance', 'in_progress', 'high',
          '15,000-rd Beretta 92FS Gen 3 locking block & TRS kit overhaul',
          ?1, ?2, NULL, NULL, 45, 78.0,
          'Scheduled armorer bench overhaul at 14,900 rds before returning to Troop D pool.',
          ?3, NULL)",
        params![admin_user_id, admin_name, &now],
    )?;

    // 5. Sample Custody Transactions (5 active checkouts, including 1 overdue!)
    let checkout_time = (now_dt - Duration::days(3)).to_rfc3339();
    let expected_ret = (now_dt + Duration::days(4)).to_rfc3339();
    let overdue_ret = (now_dt - Duration::days(2)).to_rfc3339();

    let custody_rows = [
        ("cust-sample-001", "asset-mo-002", "Sgt. Trainee 1", "DEMO-1142", "qualification", &expected_ret, "Issued with 3x17rd magazines for quarterly pistol qualification."),
        ("cust-sample-002", "asset-mo-024", "Inv. Trainee 4", "DDCC-442", "duty", &expected_ret, "Plainclothes task force assignment."),
        ("cust-sample-003", "asset-mo-033", "Cpl. Trainee 2", "DEMO-1887", "field_op", &expected_ret, "TASER 10 field pilot shift deployment."),
        ("cust-sample-004", "asset-mo-042", "Tpr. Trainee 6", "DEMO-2019", "duty", &expected_ret, "Cruiser #418 patrol rifle trunk rack issue."),
        ("cust-sample-005", "asset-mo-070", "Tpr. Trainee 5", "DEMO-3104", "range_training", &overdue_ret, "Ozark regional active-shooter exercise (OVERDUE return)."),
        ("cust-sample-006", "asset-mo-080", "Biologist Trainee 3", "CONSV-881", "field_op", &expected_ret, "Nocturnal feral-hog thermal survey."),
    ];
    for (cid, aid, recip, badge, purpose, exp_ret, note) in custody_rows {
        tx.execute(
            "INSERT OR IGNORE INTO custody_transactions
             (id, asset_id, action, actor_user_id, actor_name, recipient_user_id, recipient_name,
              recipient_badge, purpose, expected_return_at, condition, rounds_fired, malfunctions_reported,
              notes, occurred_at)
             VALUES (?1, ?2, 'checkout', ?3, ?4, NULL, ?5, ?6, ?7, ?8, 'serviceable', 0, NULL, ?9, ?10)",
            params![cid, aid, admin_user_id, admin_name, recip, badge, purpose, exp_ret, note, &checkout_time],
        )?;
    }

    // 6. Sample Ammunition Lots across 6 sites (10 lots, including 2 low-stock alerts!)
    let ammo_lots = [
        ("ammo-mo-001", default_site_id, "loc-hq-ammo", "cal-9x19", "9x19mm Parabellum", "Speer (Gold Dot / Lawman)", "Gold Dot LE Duty 124gr +P", 124.0, "JHP", "SPEER-2026-9GD", 12500, 50, 2000, 0.58, "Primary MSHP duty handgun ammunition."),
        ("ammo-mo-002", default_site_id, "loc-hq-ammo", "cal-556-nato", "5.56x45mm NATO", "Federal Premium", "XM193 Ball Training", 55.0, "FMJ", "FED-LC26-556A", 18400, 20, 3000, 0.44, "Carbine range & qualification stock."),
        ("ammo-mo-003", "site-mo-troop-c", "loc-trpc-vault", "cal-308-win", ".308 Winchester", "Federal Premium", "Gold Medal Match Sierra MatchKing", 168.0, "BTHP / OTM", "FED-GMM-308Z", 120, 20, 500, 1.45, "LOW STOCK: Reorder requisition submitted for SWAT precision rifles."),
        ("ammo-mo-004", "site-mo-troop-a", "loc-trpa-safe1", "cal-12ga-3", "12 Gauge (3\")", "Federal Premium", "Tactical FliteControl 00 Buck (LE132)", 480.0, "00 Buckshot", "FED-LE132-00B", 1250, 5, 300, 1.15, "Low-recoil patrol shotgun duty buckshot."),
        ("ammo-mo-005", "site-mo-mdc-pv", "loc-mdc-vault", "cal-22-lr", ".22 LR", "CCI", "Standard Velocity Target", 40.0, "Lead Round Nose", "CCI-SV22-2026", 15000, 50, 2500, 0.08, "CONSV East Creek Hunter Education youth training stock."),
        ("ammo-mo-006", "site-mo-troop-c", "loc-trpc-nfa", "cal-65-cm", "6.5mm Creedmoor", "Hornady", "ELD Match Precision 140gr", 140.0, "BTHP / OTM", "HRN-65CM-26B", 680, 20, 250, 1.65, "SWAT Tikka T3x TAC A1 match lot."),
        ("ammo-mo-007", "site-mo-troop-d", "loc-trpd-vault", "cal-9x19", "9x19mm Parabellum", "Blazer", "Brass Range Training 124gr", 124.0, "FMJ", "BLZ-9MM-TRPD", 6200, 50, 1500, 0.26, "Troop D annual pistol qualification stock."),
        ("ammo-mo-008", "site-mo-modoc-ac", "loc-modoc-ll", "cal-40mm-ll", "40mm Low-Velocity (40x46mm)", "Defense Technology (Safariland)", "eXact iMpact 40mm Sponge Round", 980.0, "Foam Baton", "DT-6325-DOC", 42, 6, 60, 24.50, "LOW STOCK: ACAD CERT sponge baton inventory below minimum!"),
        ("ammo-mo-009", "site-mo-modoc-ac", "loc-modoc-vault", "cal-556-nato", "5.56x45mm NATO", "Winchester Ammunition", "M855 Green Tip 62gr", 62.0, "FMJ", "WIN-M855-DOC", 4800, 20, 1000, 0.48, "Perimeter tower Mini-14 qualification stock."),
        ("ammo-mo-010", "site-mo-mdc-pv", "loc-mdc-vault", "cal-12ga-275", "12 Gauge (2.75\")", "Federal Premium", "Top Gun Target #7.5 Birdshot", 492.0, "Birdshot", "FED-TG75-CONSV", 3500, 25, 1000, 0.36, "CONSV clay & wingshooting clinic stock."),
    ];

    for (id, site_id, loc_id, cal_id, cal_name, mfr, prod, grain, btype, lot, qty, rpb, thresh, cpr, notes) in ammo_lots {
        tx.execute(
            "INSERT OR IGNORE INTO ammo_lots
             (id, site_id, location_id, caliber_id, caliber_name, manufacturer_name, product_name,
              grain_weight, bullet_type, lot_number, qty_rounds, rounds_per_box, low_stock_threshold,
              cost_per_round, expiration_date, notes, row_version, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, NULL, ?15, 1, ?16, ?16)",
            params![id, site_id, loc_id, cal_id, cal_name, mfr, prod, grain, btype, lot, qty, rpb, thresh, cpr, notes, &now],
        )?;
    }

    tx.execute(
        "INSERT OR IGNORE INTO ammo_transactions
         (id, ammo_lot_id, action, delta_rounds, actor_user_id, actor_name, recipient_name, linked_asset_id, notes, occurred_at)
         VALUES ('atx-sample-001', 'ammo-mo-003', 'range_consume', -380, ?1, ?2, 'Troop C SWAT Sniper Team', 'asset-mo-013',
          'Quarterly precision qualification reduced lot below 500-round threshold.', ?3)",
        params![admin_user_id, admin_name, &repair_time],
    )?;

    // 7. Sample Site-to-Site Transfers (1 active temp expiring in 5 days + 1 pending origin approval)
    let xfer_created = (now_dt - Duration::days(10)).to_rfc3339();
    let xfer_expires = (now_dt + Duration::days(5)).to_rfc3339();
    tx.execute(
        "INSERT OR IGNORE INTO site_transfers
         (id, transfer_number, transfer_type, origin_site_id, dest_site_id, status, expires_at,
          reminder_days_json, initiator_user_id, initiator_name, initiator_signed_at,
          origin_approver_user_id, origin_approver_name, origin_approved_at,
          receiver_user_id, receiver_name, received_at, returned_at, notes, row_version, created_at)
         VALUES
         ('xfer-sample-001', 'XFER-2026-0001', 'temporary', 'site-mo-troop-c', 'site-mo-troop-a',
          'active_temp', ?1, '[14,7,3,1]', ?2, ?3, ?4, ?2, ?3, ?4, ?2, ?3, ?4, NULL,
          'Temporary loan of LMT MARS-H .308 DMR for Troop A Joint Marksman Sustainment Course.',
          2, ?4)",
        params![&xfer_expires, admin_user_id, admin_name, &xfer_created],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO site_transfer_items
         (id, transfer_id, asset_id, dispatched_verified, received_verified, returned_verified, discrepancy_notes)
         VALUES ('xfer-item-001', 'xfer-sample-001', 'asset-mo-009', 1, 1, 0, NULL)",
        [],
    )?;

    // 8. Sample Maintenance Schedules & Pending Tasks
    let filter_ast_1 = serde_json::json!({
        "op": "AND",
        "rules": [
            { "field": "category", "cmp": "eq", "value": "rifle" },
            { "field": "barrel_length_in", "cmp": "gt", "value": 9.0 },
            { "field": "site_id", "cmp": "in", "value": [default_site_id, "site-mo-troop-a"] }
        ]
    });
    tx.execute(
        "INSERT OR IGNORE INTO maintenance_schedules
         (id, name, description, task_instructions, filter_rule_json, trigger_type,
          interval_days, interval_rounds, assigned_user_id, assigned_user_name, active,
          last_evaluated_at, created_at)
         VALUES
         ('sched-sample-001',
          'Clean barrel on rifles > 9in across HQ & Troop A',
          'Quarterly copper solvent bore cleaning, chamber carbon-ring check, and gas system inspection for patrol rifles with barrels > 9 inches.',
          '1. Verify clear. 2. Run bronze brush w/ BoreTech Eliminator. 3. Inspect throat & gas tube alignment. 4. Apply light CLP preservative coat & sign off.',
          ?1, 'calendar', 90, NULL, ?2, ?3, 1, ?4, ?4)",
        params![filter_ast_1.to_string(), admin_user_id, admin_name, &now],
    )?;

    let filter_ast_2 = serde_json::json!({
        "op": "AND",
        "rules": [
            { "field": "category", "cmp": "eq", "value": "optic" }
        ]
    });
    tx.execute(
        "INSERT OR IGNORE INTO maintenance_schedules
         (id, name, description, task_instructions, filter_rule_json, trigger_type,
          interval_days, interval_rounds, assigned_user_id, assigned_user_name, active,
          last_evaluated_at, created_at)
         VALUES
         ('sched-sample-002',
          'Annual Optic / Thermal / Light Battery Swap & Witness-Mark Check',
          'Statewide annual preventive replacement of CR2032/CR123A/Lithium AA optic & light batteries and mount torque witness-mark verification.',
          '1. Replace battery with fresh Lithium cell. 2. Inspect contacts & cap O-ring. 3. Verify emitter brightness & witness marks.',
          ?1, 'calendar', 365, NULL, ?2, ?3, 1, ?4, ?4)",
        params![filter_ast_2.to_string(), admin_user_id, admin_name, &now],
    )?;

    let task_due = (now_dt + Duration::days(7)).to_rfc3339();
    for (idx, (sched, aid)) in [
        ("sched-sample-001", "asset-mo-005"),
        ("sched-sample-001", "asset-mo-006"),
        ("sched-sample-001", "asset-mo-008"),
        ("sched-sample-002", "asset-mo-020"),
        ("sched-sample-002", "asset-mo-063"),
    ]
    .iter()
    .enumerate()
    {
        tx.execute(
            "INSERT OR IGNORE INTO maintenance_tasks
             (id, schedule_id, asset_id, assigned_user_id, assigned_user_name, due_at, status,
              completed_at, completed_by_user_id, completed_by_name, completion_notes, work_order_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', NULL, NULL, NULL, NULL, NULL, ?7)",
            params![format!("mtask-sample-00{}", idx + 1), sched, aid, admin_user_id, admin_name, &task_due, &now],
        )?;
    }

    // 9. Actionable Alerts / Notifications
    tx.execute(
        "INSERT OR IGNORE INTO notifications
         (id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at)
         VALUES
         ('notif-sample-001', ?1, 'warning', 'transfer_expiry',
          'Temporary Transfer XFER-2026-0001 Expiring in 5 Days',
          'LMT MARS-H 7.62 DMR (TRPC-DMR-009) loaned from Troop C to Troop A must be returned or extended within 5 days.',
          'site_transfer', 'xfer-sample-001', 0, ?2)",
        params![admin_user_id, &now],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO notifications
         (id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at)
         VALUES
         ('notif-sample-002', ?1, 'critical', 'ammo_low',
          'Low Stock: .308 Winchester Gold Medal Match (120 rds)',
          'Lot FED-GMM-308Z at Troop C — North Valley Vault has dropped below the 500-round threshold.',
          'ammo_lot', 'ammo-mo-003', 0, ?2)",
        params![admin_user_id, &now],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO notifications
         (id, user_id, severity, category, title, message, entity_type, entity_id, read, created_at)
         VALUES
         ('notif-sample-003', ?1, 'warning', 'overdue_checkout',
          'Overdue Checkout: TRPD-AR-070 (Daniel Defense DDM4 V7)',
          'Checked out to Tpr. Trainee 5 (DEMO-3104) — return date exceeded by 2 days.',
          'asset', 'asset-mo-070', 0, ?2)",
        params![admin_user_id, &now],
    )?;

    // 10. Immutable Audit Ledger Entry for Sample Seed Batch
    let batch_id = format!("SEED-MO-{}", Uuid::new_v4());
    append_audit_entry(
        &tx,
        AuditWriteParams {
            actor_user_id: admin_user_id,
            actor_name: admin_name,
            actor_auth_mode: "local",
            signature_hash: None,
            site_id: Some(default_site_id),
            action_type: "SAMPLE_DATA_SEEDED",
            entity_type: "system",
            entity_id: "training_dataset",
            batch_id: Some(&batch_id),
            summary: "Loaded training evaluation dataset (6 training sites, 18 vault/rack locations, 84 assets w/ BOM trees, 4 work orders, 10 ammo lots, active temporary transfer, 2 maintenance schedules).",
            before_json: None,
            after_json: Some(serde_json::json!({
                "sites_added": 5,
                "assets_added": fleet.len(),
                "ammo_lots_added": 10,
                "transfers_added": 1,
                "schedules_added": 2
            }).to_string()),
            reason_notes: Some("Expanded example 6-site training/evaluation dataset seeded."),
            workstation_id,
        },
    )?;

    tx.commit()?;
    Ok(())
}

local env = getgenv()
if env.CloverBridge or type(WebSocket) ~= "table" then
	return
end
env.CloverBridge = true

if not game:IsLoaded() then
	game.Loaded:Wait()
end

local Players = game:GetService("Players")
local RunService = game:GetService("RunService")
local HttpService = game:GetService("HttpService")
local VirtualUser = game:GetService("VirtualUser")

local URL = "ws://127.0.0.1:47621"
local BEAT = 10
local RETRY = 15
local REPORT = 30

local current = {}
local frames = {}

local readers = {}

readers[127888232241302] = function(changed)
	local RS = game:GetService("ReplicatedStorage")
	while not Players.LocalPlayer.PlayerGui:FindFirstChild("AutoSummon", true) do
		task.wait(1)
	end
	local PlayerData = require(RS.Client.PlayerData)
	local Defs = require(RS.Shared.Defs)
	local Meta = require(RS.Shared.Meta)
	local Equip = require(RS.Shared.Equip)
	local Elements = require(RS.Shared.Elements)
	local Pets = require(RS.Shared.Pets)
	local Crests = require(RS.Shared.Crests)
	PlayerData.WaitUntilLoaded()

	local function safe(f, ...)
		local ok, value = pcall(f, ...)
		return ok and value or nil
	end

	local function hero(key)
		local def = Defs.Chars[key]
		return def and def.name or key
	end

	local function paint(info)
		return info and info.name, info and info.color and info.color:ToHex()
	end

	local function sheet(x, y, w)
		return ("124610969362884/%d,%d,%d,%d/582,314"):format(x, y, w, w)
	end

	local ICONS = {
		gem = sheet(0, 120, 96),
		orb = sheet(194, 120, 96),
		egg = sheet(194, 217, 96),
		scroll = sheet(485, 120, 96),
		team = sheet(97, 120, 96),
		raid = sheet(388, 120, 96),
		day = sheet(0, 217, 96),
		ore = sheet(136, 51, 16),
		trophy = sheet(102, 51, 16),
		skull = sheet(221, 51, 16),
		token = sheet(221, 85, 16),
		power = sheet(68, 51, 16),
		star = sheet(170, 34, 16),
		bag = sheet(170, 51, 16),
		gift = sheet(85, 51, 16),
		heart = sheet(204, 34, 16),
		up = sheet(119, 51, 16),
		sword = sheet(221, 34, 16),
		shield = sheet(85, 85, 16),
		ring = sheet(51, 68, 16),
		amulet = sheet(68, 68, 16),
		boots = sheet(85, 68, 16),
		gun = sheet(238, 51, 16),
		fighter = sheet(17, 68, 16),
		healer = sheet(34, 68, 16),
		support = sheet(34, 68, 16),
		ranged = sheet(238, 51, 16),
		tank = sheet(0, 68, 16),
	}

	local GEAR = {
		{ "ring$", "ring" },
		{ "necklace", "amulet" },
		{ "pendant", "amulet" },
		{ "choker", "amulet" },
		{ "charm", "amulet" },
		{ "brooch", "amulet" },
		{ "boots", "boots" },
		{ "sandals", "boots" },
		{ "cannon", "gun" },
		{ "rifle", "gun" },
		{ "pistol", "gun" },
		{ "revolver", "gun" },
		{ "bow$", "gun" },
		{ "gun$", "gun" },
		{ "shield", "shield" },
		{ "plate", "shield" },
		{ "armor", "shield" },
		{ "helm", "shield" },
		{ "mantle", "shield" },
		{ "cloak", "shield" },
	}

	local Assets = require(RS.Client.Assets)
	local function uiIcon(name)
		return safe(function()
			local at, area, image = Assets.UIIcon(name)
			return ("%s/%d,%d,%d,%d"):format(Assets.Id(image):match("%d+$"), at.X, at.Y, area.X, area.Y)
		end)
	end

	local Images = RS:FindFirstChild("Images")
	local function pictures(own, icon, ui)
		local value = own and Images and Images:FindFirstChild(own)
		local id = value and value:IsA("StringValue") and value.Value:match("%d+$")
		local list = {}
		if id then
			list[1] = id
		end
		list[#list + 1] = ui and uiIcon(ui)
		list[#list + 1] = icon and ICONS[icon]
		return list
	end

	local function face(key, awakened)
		local def = Defs.Chars[key]
		local list = pictures(key, def and def.class or "fighter")
		local evo = awakened and pictures(key .. "_evo")[1]
		if evo then
			table.insert(list, 1, evo)
		end
		return list
	end

	local function piece(key, name)
		for _, rule in GEAR do
			if name:lower():find(rule[1]) then
				return pictures(key, rule[2])
			end
		end
		return pictures(key, "sword")
	end

	local function size(t)
		local n = 0
		for _ in t or {} do
			n += 1
		end
		return n
	end

	local function pretty(key)
		return (key:gsub("_", " "):gsub("(%a)([%w]*)", function(first, rest)
			return first:upper() .. rest
		end))
	end

	local function words(...)
		local list = {}
		for i = 1, select("#", ...) do
			local word = select(i, ...)
			if word then
				list[#list + 1] = word
			end
		end
		return table.concat(list, ", ")
	end

	local function gearNote(g)
		local grade = safe(Equip.Grade, g)
		return words("+" .. (g.l or 0), grade and "grade " .. grade.id)
	end

	local function gearLook(g)
		local def = safe(Equip.Def, g.t)
		local name = def and def.name or g.t
		local rarity, color = paint(Meta.GearRarities[g.r or def and def.r])
		return name, rarity, color, piece(g.t, name)
	end

	local function marks(key)
		local def = Defs.Chars[key]
		local class = def and safe(function()
			return Defs.ClassById[def.class]
		end)
		local element = safe(Elements.Of, key)
		local list = {}
		if class then
			list[1] = { name = pretty(def.class), icons = pictures(nil, def.class, class.icon) }
		end
		if type(element) == "string" then
			list[#list + 1] = { name = pretty(element), icons = pictures(nil, nil, "el_" .. element) }
		end
		return list
	end

	local function wears(s, key, inTeam)
		local list = {}
		local worn = s.equip and s.equip[key] or {}
		for slot = 1, Meta.GearSlots or 2 do
			local g = worn[slot] and s.gear and s.gear[worn[slot]]
			if g then
				local name, _, color, icons = gearLook(g)
				list[#list + 1] = { name = name, note = words(gearNote(g), safe(Meta.GearText, g)), color = color, icons = icons }
			elseif inTeam then
				list[#list + 1] = { name = "No gear" }
			end
		end
		local crest = s.crests and s.crests[key]
		local def = crest and safe(Crests.Def, crest)
		if def then
			local _, color = paint(safe(function()
				return Crests.Rarities[def.r]
			end))
			list[#list + 1] = { name = def.name or crest, note = safe(Crests.Text, crest), color = color, icons = pictures(crest, "star") }
		elseif inTeam then
			list[#list + 1] = { name = "No crest" }
		end
		return list
	end

	local function heroes(s)
		local list = {}
		local bonus = safe(Meta.TeamBonusOf, s) or {}
		for key, stars in s.owned or {} do
			local rarity, color = paint(safe(Defs.RarityOf, key))
			local inTeam = table.find(s.team or {}, key) ~= nil
			local awake = s.evo and s.evo[key]
			local copies = s.dupes and s.dupes[key] or 0
			list[#list + 1] = {
				name = hero(key),
				rarity = rarity,
				color = color,
				count = 1,
				icons = face(key, awake),
				note = words("Lv " .. (safe(Defs.LevelOf, s, key) or 1), awake and "awakened", copies > 0 and "+" .. copies .. (copies == 1 and " copy" or " copies")),
				equipped = inTeam,
				stars = math.clamp(math.floor(tonumber(stars) or 0), 0, 255),
				power = safe(function()
					return Meta.Power(Meta.FighterStats(s, key, nil, nil, inTeam and bonus[key] or nil))
				end),
				marks = marks(key),
				parts = wears(s, key, inTeam),
			}
		end
		for key, amount in s do
			local char = type(key) == "string" and type(amount) == "number" and amount > 0 and key:match("^sc_(.+)$")
			if char then
				local rarity, color = paint(safe(Defs.RarityOf, char))
				list[#list + 1] = { name = hero(char), rarity = rarity, color = color, count = amount, note = "Unused item", icons = face(char), marks = marks(char) }
			end
		end
		return list
	end

	local function gear(s)
		local merged, list = {}, {}
		for id, g in s.gear or {} do
			local wearer = safe(Meta.Wearer, s, id)
			local worn = type(wearer) == "string"
			local note, detail = gearNote(g), safe(Meta.GearText, g)
			local slot = not worn and table.concat({ g.t, tostring(g.r), note, tostring(detail) }, "|")
			if slot and merged[slot] then
				merged[slot].count += 1
			else
				local name, rarity, color, icons = gearLook(g)
				local item = { name = name, rarity = rarity, color = color, count = 1, note = note, detail = detail, icons = icons, equipped = worn }
				if worn then
					item.parts = { { name = hero(wearer), icons = face(wearer, s.evo and s.evo[wearer]) } }
				else
					merged[slot] = item
				end
				list[#list + 1] = item
			end
		end
		return list
	end

	local function pets(s)
		local merged, list = {}, {}
		for id, p in s.petBag or {} do
			local def = safe(Pets.Def, p.k)
			local grade = safe(Pets.Grade, p)
			local used = s.petId == id
			local note = grade and "grade " .. grade.id or nil
			local slot = table.concat({ p.k, tostring(p.st), tostring(note), tostring(used) }, "|")
			if merged[slot] then
				merged[slot].count += 1
			else
				local rarity, color = paint(safe(Pets.Rarity, p))
				merged[slot] = { name = def and def.name or p.k, rarity = rarity, color = color, count = 1, note = note, stars = p.st or 0, equipped = used, icons = pictures(p.k, "egg") }
				list[#list + 1] = merged[slot]
			end
		end
		return list
	end

	local function items(s)
		local list = {}
		local function add(name, count, own, icon, note, ui)
			if type(count) == "number" and count > 0 then
				list[#list + 1] = { name = name, count = count, note = note, icons = pictures(own, icon, ui) }
			end
		end
		add("Small scroll", s.scrolls and s.scrolls.s, nil, "scroll", nil, "xs_small")
		add("Medium scroll", s.scrolls and s.scrolls.m, nil, "scroll", nil, "xs_medium")
		add("Large scroll", s.scrolls and s.scrolls.l, nil, "scroll", nil, "xs_large")
		add("Mythic token", s.mythicTokens, "mythic_token", "token")
		add("Revive token", s.reviveTokens, nil, "heart")
		add("Arena ticket", s.arenaTickets, "arena_ticket", "token")
		add("Element key", s.elemKeys, "elemental_key", "token")
		add("Pet egg", s.petEggs, "egg_0", "egg")
		add("Beast egg", s.beastEggs, "begg_0", "egg")
		add("Winter egg", s.winterEggs, "winter_egg", "egg")
		add("Loot bag", s.lootBags, "it_lootbag", "bag")
		add("World boss bag", s.wbBags, "it_wbbag", "bag")
		for key, n in s.medals or {} do
			add(hero(key) .. " medal", n, "md_" .. key, "trophy")
		end
		for key, n in s.frags or {} do
			add(pretty(tostring(safe(Meta.FragName, key) or key):lower()), n, nil, "star", nil, "fr_" .. key)
		end
		for key, n in s.foods or {} do
			add(pretty(key), n, "food_" .. key, "heart", "Food")
		end
		for key, n in s.ingr or {} do
			add(pretty(key), n, "ing_" .. key, "gift", "Ingredient")
		end
		return list
	end

	local seen
	local function pulls(s)
		local now = { rolls = s.rolls or 0, have = {} }
		for key in s.owned or {} do
			now.have[key] = 1
		end
		for key, n in s.dupes or {} do
			now.have[key] = (now.have[key] or 0) + n
		end
		for key, n in s do
			local char = type(key) == "string" and type(n) == "number" and key:match("^sc_(.+)$")
			if char then
				now.have[char] = (now.have[char] or 0) + n
			end
		end
		local before, got = seen, {}
		seen = now
		if before and now.rolls > before.rolls then
			for key, n in now.have do
				local more = n - (before.have[key] or 0)
				if more > 0 then
					local rarity, color = paint(safe(Defs.RarityOf, key))
					got[#got + 1] = { name = hero(key), rarity = rarity, color = color, count = more, icons = face(key), note = not before.have[key] and "New" or nil }
				end
			end
		end
		return got
	end

	local pending = {}
	pulls(PlayerData.Get())
	PlayerData.Changed(function()
		for _, pull in pulls(PlayerData.Get()) do
			pending[#pending + 1] = pull
		end
		changed()
	end)

	return function()
		local s = PlayerData.Get()
		local body = {
			title = "Anime Pixel Legends",
			stats = {
				{ key = "power", icons = pictures(nil, "team", "i_power"), label = "Team power", value = safe(Meta.TeamPower, s) or 0 },
				{ key = "gems", icons = pictures(nil, "gem"), label = "Gems", value = s.gems or 0, earns = true },
				{ key = "ore", icons = pictures("ore", "ore"), label = "Ore", value = s.ore or 0, earns = true },
				{ key = "raidWins", icons = pictures(nil, "raid", "i_rush"), label = "Raid wins", value = s.raidWins or 0, earns = true },
				{ key = "abyssWins", icons = pictures(nil, "skull"), label = "Abyss wins", value = s.abyssWins or 0, earns = true },
				{ key = "crestTokens", icons = pictures("crest_token", "token"), label = "Crest tokens", value = s.crestTokens or 0, earns = true },
				{ key = "rolls", icons = pictures(nil, "orb", "i_roll"), label = "Summons", value = s.rolls or 0, earns = true },
				{ key = "level", icons = pictures(nil, "up"), label = "Level", value = s.level or 1 },
				{ key = "gearBag", icons = pictures(nil, "bag"), label = "Gear bag", value = size(s.gear), max = safe(Meta.BagCap, s) },
				{ key = "petBag", icons = pictures(nil, "egg"), label = "Pet bag", value = size(s.petBag), max = safe(Pets.Cap, s) },
				{ key = "freeAt", icons = pictures(nil, "day"), label = "Free summon", value = os.time() + math.max(0, math.floor(safe(Defs.FreeLeft, s, workspace:GetServerTimeNow()) or 0)), time = true },
			},
			pulls = pending,
		}
		local groups = {
			{ name = "Heroes", items = heroes(s) },
			{ name = "Gear", items = gear(s) },
			{ name = "Pets", items = pets(s) },
			{ name = "Items", items = items(s) },
		}
		pending = {}
		return body, groups
	end
end

local report
local dirty = false
local sentGroups
local lastReport = 0

task.spawn(function()
	local reader = readers[game.PlaceId]
	if reader then
		local ok, result = pcall(reader, function()
			dirty = true
		end)
		if ok then
			report = result
			dirty = true
		else
			warn("CloverBridge can't read this game: " .. tostring(result))
		end
	end
end)

local unsent = {}

local function news()
	if not report or not dirty or os.clock() - lastReport < REPORT then
		return nil
	end
	dirty = false
	lastReport = os.clock()
	local ok, body, groups = pcall(report)
	if not ok then
		warn("CloverBridge report failed: " .. tostring(body))
		return nil
	end
	for _, pull in body.pulls do
		unsent[#unsent + 1] = pull
	end
	body.type = "report"
	body.pulls = unsent
	for _, group in groups do
		table.sort(group.items, function(a, b)
			if a.name ~= b.name then
				return a.name < b.name
			end
			return (a.note or "") < (b.note or "")
		end)
	end
	local text = HttpService:JSONEncode(groups)
	if text ~= sentGroups then
		body.groups = groups
	end
	return HttpService:JSONEncode(body), text
end

RunService.RenderStepped:Connect(function(dt)
	if current.measure and #frames < 4000 then
		frames[#frames + 1] = dt
	end
end)

local function sample()
	local count = #frames
	if count == 0 then
		return nil
	end
	local total = 0
	for _, dt in frames do
		total += dt
	end
	table.sort(frames)
	local worst = frames[math.max(1, math.floor(count * 0.99))]
	table.clear(frames)
	return count / total, 1 / worst
end

local nextPress = 0

task.spawn(function()
	while true do
		task.wait(5)
		local minutes = current.antiAfkMin
		if minutes and os.clock() >= nextPress then
			nextPress = os.clock() + minutes * 60
			pcall(function()
				VirtualUser:CaptureController()
				VirtualUser:ClickButton2(Vector2.new())
			end)
		end
	end
end)

local hidden = false
local capped = false

local function show3d()
	if hidden then
		hidden = false
		RunService:Set3dRenderingEnabled(true)
	end
end

local function apply(settings)
	current = settings
	if settings.render3d == false then
		hidden = true
		RunService:Set3dRenderingEnabled(false)
	else
		show3d()
	end
	if setfpscap and (settings.fpsCap or capped) then
		capped = settings.fpsCap ~= nil
		setfpscap(settings.fpsCap or 0)
	end
	if settings.antiAfkMin then
		nextPress = math.min(nextPress, os.clock() + settings.antiAfkMin * 60)
	end
end

local function beat()
	local fps, low = sample()
	if fps then
		return HttpService:JSONEncode({ type = "beat", fps = fps, low = low })
	end
	return '{"type":"beat"}'
end

local function hello()
	return HttpService:JSONEncode({
		type = "hello",
		userId = Players.LocalPlayer.UserId,
		placeId = game.PlaceId,
		jobId = game.JobId,
		hub = env.CloverHubName,
	})
end

while true do
	local ok, ws = pcall(WebSocket.connect, URL)
	if ok and ws then
		local open = true
		ws.OnMessage:Connect(function(text)
			local decoded, msg = pcall(HttpService.JSONDecode, HttpService, text)
			if decoded and type(msg) == "table" and msg.type == "apply" then
				apply(msg)
			end
		end)
		ws.OnClose:Connect(function()
			open = false
		end)
		pcall(ws.Send, ws, hello())
		sentGroups = nil
		dirty = true
		while open do
			task.wait(BEAT)
			if not pcall(ws.Send, ws, beat()) then
				break
			end
			local text, groups = news()
			if text and pcall(ws.Send, ws, text) then
				sentGroups = groups
				table.clear(unsent)
			end
		end
		show3d()
	end
	task.wait(RETRY)
end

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

local current = {}
local frames = {}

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
		while open do
			task.wait(BEAT)
			if not pcall(ws.Send, ws, beat()) then
				break
			end
		end
		show3d()
	end
	task.wait(RETRY)
end

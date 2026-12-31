-- Each player moves an object with the arrow keys. The server decides where objects are, and
-- the players see them go there smoothly.

transport "udp"
rate(30)

message("move", {
    from = "client",
    ordered = true,
    fields = {
        { "x", "i8" },
        { "z", "i8" },
    },
})

message("place", {
    from = "server",
    ordered = true,
    fields = {
        { "object", "object" },
        { "position", "vector" },
    },
})

local speed = 3
local wishes = {}
local places = {}

on_tick("client", function()
    send("move", { x = axis("Left", "Right"), z = axis("Up", "Down") })
end)

on_receive("move", function(values, player)
    wishes[player] = {
        x = math.max(-1, math.min(1, values.x)),
        z = math.max(-1, math.min(1, values.z)),
    }
end)

on_leave(function(player)
    wishes[player] = nil
end)

on_tick("server", function()
    for _, player in ipairs(players()) do
        local wish = wishes[player]
        local object = player_object(player)
        if wish and object then
            local position = get(object, "scene.transform", "translation")
            position[1] = position[1] + wish.x * speed * delta()
            position[3] = position[3] + wish.z * speed * delta()
            set(object, "scene.transform", "translation", position)
            send("place", { object = object, position = position })
        end
    end
end)

on_receive("place", function(values)
    places[values.object] = values.position
end)

on_frame("client", function()
    for object, place in pairs(places) do
        local position = get(object, "scene.transform", "translation")
        local part = 1 - math.exp(-15 * delta())
        set(object, "scene.transform", "translation", mix(position, place, part))
    end
end)

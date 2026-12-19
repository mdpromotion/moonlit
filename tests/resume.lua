mp.register_event('file-loaded', function()
    mp.add_timeout(0.6, function()
        local ok = mp.get_property_number('time-pos',0) >= 120
            and mp.get_property_number('aid') == 2
            and mp.get_property_number('sid') == 2
        mp.commandv('quit',ok and '0' or '1')
    end)
end)

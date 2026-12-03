package com.pos.newUI.settings

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.pos.common
import com.pos.core.config.App
import com.pos.newUI.AppState
import com.pos.newUI.Screen
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.GlobalScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun WorkingKeysScreen() {
    var isLoading by remember { mutableStateOf(true) }
    var kcvValues by remember { mutableStateOf<Map<String, String>>(emptyMap()) }

    BackHandler {
        AppState.setActiveScreen(Screen.Settings)
    }

    AppState.setAppTitle("Working Keys")

    LaunchedEffect(Unit) {
        isLoading = true
        kcvValues = emptyMap()




            val loadedValues = try { withContext(Dispatchers.IO) {
                val core = common!!.core
                mapOf(
                    "MK KCV" to core.getMKkcv(),
                    "KLK KCV" to core.getKLKkcv(),
                    "PIN KCV" to core.getPINkcv(),
                    "MAC KCV" to core.getMACkcv(),
                    "ENC KCV" to core.getENCkcv()
                )
            }
        }catch(e : Exception){
            AppState.showError(e.localizedMessage)
            emptyMap()
        }

        kcvValues = loadedValues
        isLoading = false
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        if (isLoading) {
            Box(
                modifier = Modifier.weight(1f).fillMaxWidth(),
                contentAlignment = Alignment.Center
            ) {
                CircularProgressIndicator()
            }
        } else {
            Card(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth()
                    .shadow(6.dp, RoundedCornerShape(12.dp)),
                shape = RoundedCornerShape(12.dp),
                colors = CardDefaults.cardColors(containerColor = Color.White)
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp)
                ) {
                    LazyColumn {
                        items(kcvValues.entries.toList()) { (key, value) ->
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(vertical = 4.dp),
                                horizontalArrangement = Arrangement.SpaceBetween
                            ) {
                                Text(text = key, fontSize = 16.sp, color = Color.Black)
                                Text(text = value, fontSize = 16.sp, color = Color.Blue)
                            }
                        }
                    }
                }
            }
        }

        Spacer(modifier = Modifier.height(16.dp))

        Button(
            onClick = {
                GlobalScope.launch(Dispatchers.Main) {
                    try {
                        common!!.core.keysLoad { v1, v2 -> common?.showInfoScreen(v1, v2) }
                        AppState.setActiveScreen(Screen.Settings)
                    } catch (e: Exception) {
                        e.printStackTrace()
                        AppState.showError(e.localizedMessage)
                    }
                }
            },
            modifier = Modifier
                .fillMaxWidth()
                .height(60.dp),
            shape = RoundedCornerShape(12.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = Color(0xFF007AFF),
                contentColor = Color.White
            ),
            elevation = ButtonDefaults.buttonElevation(8.dp)
        ) {
            Text("Renew Working Keys", fontSize = 18.sp)
        }
    }
}